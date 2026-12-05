use crate::logger;
use crate::models::ResolvedRelayStream;
use reqwest::Client;
use rodio::cpal;
use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::cpal::Sample as CpalSample;
use rodio::dynamic_mixer::{self, DynamicMixer, DynamicMixerController};
use rodio::{Sink, Source};
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Once};
use std::thread;
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CodecParameters, Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

#[derive(Debug, Clone)]
pub struct HlsSegment {
    pub url: String,
    pub start_ms: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone)]
pub enum ActiveStreamSource {
    Progressive {
        bytes: Arc<Vec<u8>>,
        duration_ms: u64,
    },
    Hls {
        init_bytes: Option<Arc<Vec<u8>>>,
        segments: Vec<HlsSegment>,
        total_duration_ms: u64,
    },
}

impl ActiveStreamSource {
    pub fn duration_ms(&self) -> u64 {
        match self {
            ActiveStreamSource::Progressive { duration_ms, .. } => *duration_ms,
            ActiveStreamSource::Hls {
                total_duration_ms, ..
            } => *total_duration_ms,
        }
    }
}

enum AudioCmd {
    StartTrack {
        epoch: u64,
        decoded: SymphoniaSource,
        volume: f32,
        base_pos_ms: u64,
        all_loaded: bool,
        reply: tokio::sync::oneshot::Sender<Result<(), String>>,
    },
    AppendChunk {
        epoch: u64,
        decoded: SymphoniaSource,
    },
    MarkAllLoaded {
        epoch: u64,
    },
    Pause,
    Resume,
    Stop,
    SetVolume(f32),
}

struct CountingSource {
    inner: SymphoniaSource,
    played_samples: Arc<AtomicU64>,
    local_samples: u64,
}

impl CountingSource {
    fn new(inner: SymphoniaSource, played_samples: Arc<AtomicU64>) -> Self {
        Self {
            inner,
            played_samples,
            local_samples: 0,
        }
    }
}

impl Iterator for CountingSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        match self.inner.next() {
            Some(sample) => {
                self.local_samples += 1;
                if self.local_samples >= 1024 {
                    self.played_samples
                        .fetch_add(self.local_samples, Ordering::Relaxed);
                    self.local_samples = 0;
                }
                Some(sample)
            }
            None => {
                if self.local_samples > 0 {
                    self.played_samples
                        .fetch_add(self.local_samples, Ordering::Relaxed);
                    self.local_samples = 0;
                }
                None
            }
        }
    }
}

impl Source for CountingSource {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

struct SharedBytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        self.0.as_slice()
    }
}

struct LoudnessAccumulator {
    channels: usize,
    sample_rate: usize,
    block_frames: usize,
    step_frames: usize,
    block_energies: Vec<f64>,
    ring: [f64; 4],
    ring_pos: usize,
    cur_energy: f64,
    frames_in_step: usize,
    frames_done: usize,
}

impl LoudnessAccumulator {
    fn new(sample_rate: u32, channels: u16) -> Self {
        let ch = channels.max(1) as usize;
        let sr = sample_rate.max(1) as usize;
        let block_frames = ((sr as f64 * 0.4).round() as usize).max(1);
        let step_frames = (block_frames / 4).max(1);
        Self {
            channels: ch,
            sample_rate: sr,
            block_frames,
            step_frames,
            block_energies: Vec::new(),
            ring: [0.0; 4],
            ring_pos: 0,
            cur_energy: 0.0,
            frames_in_step: 0,
            frames_done: 0,
        }
    }

    fn push_samples(&mut self, samples: &[f32]) {
        for frame in samples.chunks_exact(self.channels) {
            let mut frame_power = 0.0_f64;
            for &s in frame {
                let v = s as f64;
                frame_power += v * v;
            }
            self.cur_energy += frame_power;
            self.frames_in_step += 1;
            self.frames_done += 1;

            if self.frames_in_step >= self.step_frames {
                self.ring[self.ring_pos] = self.cur_energy / (self.step_frames as f64);
                self.ring_pos = (self.ring_pos + 1) % 4;
                self.cur_energy = 0.0;
                self.frames_in_step = 0;
                if self.frames_done >= self.block_frames {
                    let mean_block =
                        (self.ring[0] + self.ring[1] + self.ring[2] + self.ring[3]) * 0.25;
                    self.block_energies.push(mean_block);
                }
            }
        }
    }

    fn finish(self) -> Option<f32> {
        if self.frames_done < (self.sample_rate / 2).max(1)
            || self.frames_done < self.block_frames
            || self.block_energies.is_empty()
        {
            return None;
        }

        let abs_gate = 10_f64.powf((-70.0 + 0.691) / 10.0);
        let mut abs_sum = 0.0_f64;
        let mut abs_count = 0usize;
        for &e in &self.block_energies {
            if e > abs_gate {
                abs_sum += e;
                abs_count += 1;
            }
        }
        if abs_count == 0 {
            return None;
        }

        let ungated_mean = abs_sum / (abs_count as f64);
        let ungated_lufs = -0.691 + 10.0 * ungated_mean.log10();
        let rel_gate = 10_f64.powf(((ungated_lufs - 10.0) + 0.691) / 10.0);

        let mut rel_sum = 0.0_f64;
        let mut rel_count = 0usize;
        for &e in &self.block_energies {
            if e > abs_gate && e > rel_gate {
                rel_sum += e;
                rel_count += 1;
            }
        }
        if rel_count == 0 {
            return None;
        }

        let rel_mean = rel_sum / (rel_count as f64);
        let integrated_lufs = -0.691 + 10.0 * rel_mean.log10();
        if !integrated_lufs.is_finite() {
            return None;
        }

        Some(((integrated_lufs - (-14.0)) as f32).clamp(-24.0, 18.0))
    }
}

#[cfg(test)]
fn measure_samples_loudness_db(samples: &[f32], sample_rate: u32, channels: u16) -> Option<f32> {
    let mut acc = LoudnessAccumulator::new(sample_rate, channels);
    acc.push_samples(samples);
    acc.finish()
}

pub fn measure_bytes_loudness_db(bytes: Arc<Vec<u8>>) -> Option<f32> {
    std::panic::catch_unwind(move || {
        let is_mp4 = bytes.len() >= 8 && &bytes[4..8] == b"ftyp";
        let mut hint = Hint::new();
        if is_mp4 {
            hint.with_extension("mp4");
        }

        let mss = MediaSourceStream::new(Box::new(Cursor::new(SharedBytes(bytes))), Default::default());
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .ok()?;

        let mut format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)?;
        let track_id = track.id;
        let mut decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .ok()?;

        let mut acc: Option<LoudnessAccumulator> = None;
        let mut sample_buf: Option<SampleBuffer<f32>> = None;

        loop {
            let packet = match format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break;
                }
                Err(SymphoniaError::ResetRequired) => {
                    decoder.reset();
                    continue;
                }
                Err(_) => break,
            };

            if packet.track_id() != track_id {
                continue;
            }

            match decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    let needed_samples = decoded.frames().saturating_mul(spec.channels.count());
                    if needed_samples == 0 {
                        continue;
                    }
                    let need_alloc = sample_buf
                        .as_ref()
                        .map_or(true, |b| b.capacity() < needed_samples);
                    if need_alloc {
                        sample_buf = Some(SampleBuffer::<f32>::new(
                            decoded.capacity().max(decoded.frames()) as u64,
                            spec,
                        ));
                    }
                    let buf = sample_buf.as_mut().expect("allocated");
                    buf.copy_interleaved_ref(decoded);
                    let a = acc.get_or_insert_with(|| {
                        LoudnessAccumulator::new(spec.rate, spec.channels.count() as u16)
                    });
                    a.push_samples(buf.samples());
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::ResetRequired) => {
                    decoder.reset();
                    continue;
                }
                Err(_) => break,
            }
        }

        acc.and_then(LoudnessAccumulator::finish)
    })
    .ok()
    .flatten()
}

fn estimate_duration_ms(params: &CodecParameters) -> u64 {
    if let (Some(n_frames), Some(tb)) = (params.n_frames, params.time_base) {
        let time = tb.calc_time(n_frames);
        let ms = time
            .seconds
            .saturating_mul(1000)
            .saturating_add((time.frac * 1000.0).round() as u64);
        if ms > 0 {
            return ms;
        }
    }
    if let (Some(n_frames), Some(sr)) = (params.n_frames, params.sample_rate) {
        if sr > 0 {
            return ((n_frames as u128 * 1000) / sr as u128) as u64;
        }
    }
    0
}

pub struct SymphoniaSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    sample_rate: u32,
    channels: u16,
    duration_ms: u64,
    sample_buf: Option<SampleBuffer<f32>>,
    pcm_buf: Vec<f32>,
    pcm_pos: usize,
    finished: bool,
}

impl SymphoniaSource {
    pub fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    pub fn open(bytes: Arc<Vec<u8>>, skip_ms: u64) -> Result<Self, String> {
        let result = std::panic::catch_unwind(move || Self::open_inner(bytes, skip_ms));
        match result {
            Ok(res) => res,
            Err(panic_val) => {
                let msg = if let Some(s) = panic_val.downcast_ref::<&str>() {
                    (*s).to_string()
                } else if let Some(s) = panic_val.downcast_ref::<String>() {
                    s.clone()
                } else {
                    "unknown panic".to_string()
                };
                Err(format!("Decoder panic: {msg}"))
            }
        }
    }

    fn open_inner(bytes: Arc<Vec<u8>>, skip_ms: u64) -> Result<Self, String> {
        let len = bytes.len();
        let is_mp4 = bytes.len() >= 8 && &bytes[4..8] == b"ftyp";
        let mut hint = Hint::new();
        if is_mp4 {
            hint.with_extension("mp4");
        }

        let mss = MediaSourceStream::new(Box::new(Cursor::new(SharedBytes(bytes))), Default::default());
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|e| format!("Symphonia probe error (len={len}, mp4={is_mp4}): {e}"))?;

        let mut format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| "В потоке не найдена аудиодорожка".to_string())?;
        let track_id = track.id;
        let codec_params = track.codec_params.clone();
        let time_base = codec_params.time_base;
        let duration_ms = estimate_duration_ms(&codec_params);
        let sample_rate = codec_params.sample_rate.unwrap_or(44_100);
        let channels = codec_params
            .channels
            .map(|c| c.count() as u16)
            .unwrap_or(2);

        let mut decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|e| format!("Symphonia codec error: {e}"))?;

        let mut skip_ms_rem = 0u64;
        if skip_ms > 0 {
            let seek_res = format.seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::from(Duration::from_millis(skip_ms)),
                    track_id: Some(track_id),
                },
            );
            match seek_res {
                Ok(seeked) => {
                    decoder.reset();
                    if seeked.required_ts > seeked.actual_ts {
                        if let Some(tb) = time_base {
                            let delta = tb.calc_time(seeked.required_ts - seeked.actual_ts);
                            skip_ms_rem = delta
                                .seconds
                                .saturating_mul(1000)
                                .saturating_add((delta.frac * 1000.0).round() as u64);
                        }
                    }
                }
                Err(_) => {
                    skip_ms_rem = skip_ms;
                }
            }
        }

        let mut source = Self {
            format,
            decoder,
            track_id,
            sample_rate,
            channels,
            duration_ms,
            sample_buf: None,
            pcm_buf: Vec::new(),
            pcm_pos: 0,
            finished: false,
        };

        let mut skip_samples_opt: Option<usize> = if skip_ms_rem == 0 { Some(0) } else { None };
        loop {
            if !source.decode_next_packet() {
                return Err(format!(
                    "Декодер не выдал ни одного сэмпла (len={len}, mp4={is_mp4})"
                ));
            }
            let skip_samples = *skip_samples_opt.get_or_insert_with(|| {
                ((skip_ms_rem as u128 * source.sample_rate as u128 / 1000) as usize)
                    .saturating_mul(source.channels as usize)
            });
            if source.pcm_buf.len() <= skip_samples {
                skip_samples_opt = Some(skip_samples - source.pcm_buf.len());
                source.pcm_buf.clear();
                source.pcm_pos = 0;
                continue;
            }
            if skip_samples > 0 {
                source.pcm_pos = skip_samples;
            }
            break;
        }

        Ok(source)
    }

    fn decode_next_packet(&mut self) -> bool {
        if self.finished {
            return false;
        }
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    self.finished = true;
                    return false;
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(_) => {
                    self.finished = true;
                    return false;
                }
            };

            if packet.track_id() != self.track_id {
                continue;
            }

            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    self.sample_rate = spec.rate.max(1);
                    self.channels = (spec.channels.count() as u16).max(1);
                    let needed_samples = decoded.frames().saturating_mul(self.channels as usize);
                    if needed_samples == 0 {
                        continue;
                    }
                    let need_alloc = self
                        .sample_buf
                        .as_ref()
                        .map_or(true, |b| b.capacity() < needed_samples);
                    if need_alloc {
                        self.sample_buf = Some(SampleBuffer::<f32>::new(
                            decoded.capacity().max(decoded.frames()) as u64,
                            spec,
                        ));
                    }
                    let buf = self.sample_buf.as_mut().expect("allocated");
                    buf.copy_interleaved_ref(decoded);
                    self.pcm_buf.clear();
                    self.pcm_buf.extend_from_slice(buf.samples());
                    self.pcm_pos = 0;
                    return !self.pcm_buf.is_empty();
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(_) => {
                    self.finished = true;
                    return false;
                }
            }
        }
    }
}

impl Iterator for SymphoniaSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.pcm_pos < self.pcm_buf.len() {
                let s = self.pcm_buf[self.pcm_pos];
                self.pcm_pos += 1;
                return Some(s);
            }
            if self.finished || !self.decode_next_packet() {
                return None;
            }
        }
    }
}

impl Source for SymphoniaSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        if self.duration_ms > 0 {
            Some(Duration::from_millis(self.duration_ms))
        } else {
            None
        }
    }
}

const TARGET_AUDIO_BUFFER_MS: u32 = 150;

const BOOST_DONE: u8 = 1 << 0;
const BOOST_TIME_CRITICAL_OK: u8 = 1 << 1;
const BOOST_MMCSS_AUDIO: u8 = 1 << 2;
const BOOST_MMCSS_PRO_AUDIO: u8 = 1 << 3;
const BOOST_MMCSS_PRIO_OK: u8 = 1 << 4;

fn choose_buffer_size(sample_rate: u32, supported: &cpal::SupportedBufferSize) -> cpal::BufferSize {
    if sample_rate == 0 {
        return cpal::BufferSize::Default;
    }
    let desired = ((sample_rate as u64) * (TARGET_AUDIO_BUFFER_MS as u64) / 1000)
        .clamp(1, u32::MAX as u64) as u32;
    match *supported {
        cpal::SupportedBufferSize::Range { min, max } if max > 0 && min <= max => {
            cpal::BufferSize::Fixed(desired.clamp(min.max(1), max))
        }
        cpal::SupportedBufferSize::Unknown => cpal::BufferSize::Fixed(desired),
        _ => cpal::BufferSize::Default,
    }
}

/// Raises the OS audio render thread priority inside the first callback.
///
/// cpal 0.15.3 passes `GetCurrentThreadId()` instead of `GetCurrentThread()` to
/// `SetThreadPriority`, which silently fails with `ERROR_INVALID_HANDLE` and leaves the WASAPI
/// render thread at Normal priority without MMCSS scheduling.
#[cfg(windows)]
fn boost_audio_render_thread() -> u8 {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
        fn LoadLibraryA(lp_lib_file_name: *const u8) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, proc_name: *const u8) -> *const c_void;
    }

    const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;
    const AVRT_PRIORITY_HIGH: i32 = 1;

    let mut flags = BOOST_DONE;

    unsafe {
        if SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) != 0 {
            flags |= BOOST_TIME_CRITICAL_OK;
        }

        let avrt = LoadLibraryA(b"avrt.dll\0".as_ptr());
        if !avrt.is_null() {
            let set_chars_ptr = GetProcAddress(avrt, b"AvSetMmThreadCharacteristicsW\0".as_ptr());
            let set_prio_ptr = GetProcAddress(avrt, b"AvSetMmThreadPriority\0".as_ptr());
            if !set_chars_ptr.is_null() {
                type SetCharsFn = unsafe extern "system" fn(*const u16, *mut u32) -> *mut c_void;
                let set_chars: SetCharsFn = std::mem::transmute(set_chars_ptr);

                const PRO_AUDIO: [u16; 10] = [
                    b'P' as u16, b'r' as u16, b'o' as u16, b' ' as u16, b'A' as u16, b'u' as u16,
                    b'd' as u16, b'i' as u16, b'o' as u16, 0,
                ];
                const AUDIO: [u16; 6] = [
                    b'A' as u16, b'u' as u16, b'd' as u16, b'i' as u16, b'o' as u16, 0,
                ];

                let mut task_index: u32 = 0;
                let mut mmcss_handle = set_chars(PRO_AUDIO.as_ptr(), &mut task_index);
                if !mmcss_handle.is_null() {
                    flags |= BOOST_MMCSS_PRO_AUDIO;
                } else {
                    task_index = 0;
                    mmcss_handle = set_chars(AUDIO.as_ptr(), &mut task_index);
                    if !mmcss_handle.is_null() {
                        flags |= BOOST_MMCSS_AUDIO;
                    }
                }

                if !mmcss_handle.is_null() && !set_prio_ptr.is_null() {
                    type SetPrioFn = unsafe extern "system" fn(*mut c_void, i32) -> i32;
                    let set_prio: SetPrioFn = std::mem::transmute(set_prio_ptr);
                    if set_prio(mmcss_handle, AVRT_PRIORITY_HIGH) != 0 {
                        flags |= BOOST_MMCSS_PRIO_OK;
                    }
                }
                // Intentionally keep mmcss_handle registered for the lifetime of the WASAPI thread.
            }
        }
    }

    flags
}

#[cfg(not(windows))]
fn boost_audio_render_thread() -> u8 {
    BOOST_DONE
}

fn format_boost_flags(flags: u8) -> String {
    let time_critical = (flags & BOOST_TIME_CRITICAL_OK) != 0;
    let mmcss = if (flags & BOOST_MMCSS_PRO_AUDIO) != 0 {
        "Pro Audio"
    } else if (flags & BOOST_MMCSS_AUDIO) != 0 {
        "Audio"
    } else {
        "none"
    };
    let mmcss_prio = (flags & BOOST_MMCSS_PRIO_OK) != 0;
    format!("time_critical={time_critical} mmcss={mmcss} mmcss_prio={mmcss_prio}")
}

fn build_typed_output_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut mixer_rx: DynamicMixer<f32>,
    boost_flags: Arc<AtomicU8>,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let boosted = Once::new();
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            boosted.call_once(|| {
                let flags = boost_audio_render_thread();
                boost_flags.store(flags, Ordering::Release);
            });
            for slot in data.iter_mut() {
                *slot = mixer_rx
                    .next()
                    .map(CpalSample::from_sample)
                    .unwrap_or(T::EQUILIBRIUM);
            }
        },
        |err| {
            logger::log("audio", format!("Output stream error: {err}"));
        },
        None,
    )
}

fn build_output_stream_for_format(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    boost_flags: Arc<AtomicU8>,
) -> Result<(Arc<DynamicMixerController<f32>>, cpal::Stream), cpal::BuildStreamError> {
    let (mixer_tx, mixer_rx) =
        dynamic_mixer::mixer::<f32>(config.channels, config.sample_rate.0);
    let stream = match sample_format {
        cpal::SampleFormat::F32 => {
            build_typed_output_stream::<f32>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::F64 => {
            build_typed_output_stream::<f64>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::I8 => {
            build_typed_output_stream::<i8>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::I16 => {
            build_typed_output_stream::<i16>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::I32 => {
            build_typed_output_stream::<i32>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::I64 => {
            build_typed_output_stream::<i64>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::U8 => {
            build_typed_output_stream::<u8>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::U16 => {
            build_typed_output_stream::<u16>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::U32 => {
            build_typed_output_stream::<u32>(device, config, mixer_rx, boost_flags)?
        }
        cpal::SampleFormat::U64 => {
            build_typed_output_stream::<u64>(device, config, mixer_rx, boost_flags)?
        }
        _ => return Err(cpal::BuildStreamError::StreamConfigNotSupported),
    };
    Ok((mixer_tx, stream))
}

struct AudioOutput {
    _stream: cpal::Stream,
    mixer: Arc<DynamicMixerController<f32>>,
    boost_flags: Arc<AtomicU8>,
}

impl AudioOutput {
    fn try_default() -> Result<Self, String> {
        let host = cpal::default_host();
        if let Some(default_device) = host.default_output_device() {
            match Self::try_from_device(&default_device) {
                Ok(out) => return Ok(out),
                Err(first_err) => {
                    logger::log(
                        "audio",
                        format!("Default output device failed ({first_err}), trying alternatives"),
                    );
                    if let Ok(devices) = host.output_devices() {
                        for dev in devices {
                            if let Ok(out) = Self::try_from_device(&dev) {
                                return Ok(out);
                            }
                        }
                    }
                    return Err(first_err);
                }
            }
        }

        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                if let Ok(out) = Self::try_from_device(&dev) {
                    return Ok(out);
                }
            }
        }

        Err("Не найдено ни одного аудиоустройства вывода".to_string())
    }

    fn try_from_device(device: &cpal::Device) -> Result<Self, String> {
        let dev_name = device.name().unwrap_or_else(|_| "unknown".to_string());
        let supported = device
            .default_output_config()
            .map_err(|e| format!("default_output_config ({dev_name}): {e}"))?;
        let sample_format = supported.sample_format();
        let sample_rate = supported.sample_rate().0;
        let channels = supported.channels();
        let preferred_buf = choose_buffer_size(sample_rate, supported.buffer_size());

        let mut cfg = supported.config();
        cfg.buffer_size = preferred_buf;

        let boost_flags = Arc::new(AtomicU8::new(0));
        let (used_buf, mixer, stream) = match build_output_stream_for_format(
            device,
            &cfg,
            sample_format,
            Arc::clone(&boost_flags),
        ) {
            Ok((mixer, stream)) => (preferred_buf, mixer, stream),
            Err(first_err) if matches!(preferred_buf, cpal::BufferSize::Fixed(_)) => {
                logger::log(
                    "audio",
                    format!(
                        "Fixed buffer ({preferred_buf:?}) failed on \"{dev_name}\": {first_err}; falling back to Default"
                    ),
                );
                cfg.buffer_size = cpal::BufferSize::Default;
                let (mixer, stream) = build_output_stream_for_format(
                    device,
                    &cfg,
                    sample_format,
                    Arc::clone(&boost_flags),
                )
                .map_err(|e| format!("build_output_stream fallback ({dev_name}): {e}"))?;
                (cpal::BufferSize::Default, mixer, stream)
            }
            Err(e) => {
                return Err(format!("build_output_stream ({dev_name}): {e}"));
            }
        };

        stream
            .play()
            .map_err(|e| format!("stream.play ({dev_name}): {e}"))?;

        let buf_desc = match used_buf {
            cpal::BufferSize::Fixed(frames) => {
                let ms = if sample_rate > 0 {
                    (frames as u64 * 1000) / sample_rate as u64
                } else {
                    0
                };
                format!("Fixed({frames} frames ~{ms}ms)")
            }
            cpal::BufferSize::Default => "Default".to_string(),
        };

        logger::log(
            "audio",
            format!(
                "Audio OutputStream initialized OK: device=\"{dev_name}\" rate={sample_rate}Hz ch={channels} fmt={sample_format} buf={buf_desc}"
            ),
        );

        Ok(Self {
            _stream: stream,
            mixer,
            boost_flags,
        })
    }

    fn new_sink(&self) -> Sink {
        let (sink, queue_rx) = Sink::new_idle();
        self.mixer.add(queue_rx);
        sink
    }
}

#[derive(Clone)]
pub struct AudioEngine {
    tx: mpsc::Sender<AudioCmd>,
    epoch: Arc<AtomicU64>,
    queued_len: Arc<AtomicUsize>,
    position_ms: Arc<AtomicU64>,
    all_loaded: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let epoch = Arc::new(AtomicU64::new(0));
        let queued_len = Arc::new(AtomicUsize::new(0));
        let position_ms = Arc::new(AtomicU64::new(0));
        let all_loaded = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));

        let queued_len_thread = Arc::clone(&queued_len);
        let position_ms_thread = Arc::clone(&position_ms);
        let all_loaded_thread = Arc::clone(&all_loaded);
        let finished_thread = Arc::clone(&finished);

        thread::spawn(move || {
            let output = match AudioOutput::try_default() {
                Ok(out) => out,
                Err(e) => {
                    logger::log("audio", format!("AudioOutput::try_default FAILED: {e}"));
                    while let Ok(cmd) = rx.recv() {
                        if let AudioCmd::StartTrack { reply, .. } = cmd {
                            let _ = reply.send(Err(format!("Аудиоустройство недоступно: {e}")));
                        }
                    }
                    return;
                }
            };
            let mut boost_logged = false;
            let mut sink: Option<Sink> = None;
            let mut active_epoch: u64 = 0;
            let mut base_pos_ms: u64 = 0;
            let played_samples = Arc::new(AtomicU64::new(0));
            let mut active_sample_rate: u32 = 44_100;
            let mut active_channels: u16 = 2;

            loop {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(cmd) => match cmd {
                        AudioCmd::StartTrack {
                            epoch,
                            decoded,
                            volume,
                            base_pos_ms: start_base_ms,
                            all_loaded: start_all_loaded,
                            reply,
                        } => {
                            if let Some(old) = sink.take() {
                                old.stop();
                            }
                            active_epoch = epoch;
                            base_pos_ms = start_base_ms;
                            played_samples.store(0, Ordering::Relaxed);
                            active_sample_rate = decoded.sample_rate().max(1);
                            active_channels = decoded.channels().max(1);
                            position_ms_thread.store(base_pos_ms, Ordering::Relaxed);
                            all_loaded_thread.store(start_all_loaded, Ordering::Relaxed);
                            finished_thread.store(false, Ordering::SeqCst);

                            let new_sink = output.new_sink();
                            new_sink.set_volume(volume.clamp(0.0, 1.0));
                            let counting =
                                CountingSource::new(decoded, Arc::clone(&played_samples));
                            new_sink.append(counting);
                            new_sink.play();
                            queued_len_thread.store(new_sink.len(), Ordering::Relaxed);
                            logger::log(
                                "audio",
                                format!(
                                    "Sink playing epoch={epoch} vol={:.3} base={}ms rate={}Hz ch={} queue={}",
                                    volume,
                                    base_pos_ms,
                                    active_sample_rate,
                                    active_channels,
                                    new_sink.len()
                                ),
                            );
                            sink = Some(new_sink);
                            let _ = reply.send(Ok(()));
                        }
                        AudioCmd::AppendChunk { epoch, decoded } => {
                            if epoch != active_epoch {
                                continue;
                            }
                            if let Some(ref s) = sink {
                                let counting =
                                    CountingSource::new(decoded, Arc::clone(&played_samples));
                                s.append(counting);
                                queued_len_thread.store(s.len(), Ordering::Relaxed);
                            }
                        }
                        AudioCmd::MarkAllLoaded { epoch } => {
                            if epoch == active_epoch {
                                all_loaded_thread.store(true, Ordering::Relaxed);
                            }
                        }
                        AudioCmd::Pause => {
                            if let Some(ref s) = sink {
                                s.pause();
                            }
                        }
                        AudioCmd::Resume => {
                            if let Some(ref s) = sink {
                                s.play();
                            }
                        }
                        AudioCmd::Stop => {
                            active_epoch = 0;
                            base_pos_ms = 0;
                            played_samples.store(0, Ordering::Relaxed);
                            position_ms_thread.store(0, Ordering::Relaxed);
                            all_loaded_thread.store(false, Ordering::Relaxed);
                            finished_thread.store(false, Ordering::SeqCst);
                            queued_len_thread.store(0, Ordering::Relaxed);
                            if let Some(old) = sink.take() {
                                old.stop();
                            }
                        }
                        AudioCmd::SetVolume(vol) => {
                            if let Some(ref s) = sink {
                                s.set_volume(vol.clamp(0.0, 1.0));
                            }
                        }
                    },
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }

                if !boost_logged {
                    let flags = output.boost_flags.load(Ordering::Acquire);
                    if flags & BOOST_DONE != 0 {
                        logger::log(
                            "audio",
                            format!("WASAPI render thread priority: {}", format_boost_flags(flags)),
                        );
                        boost_logged = true;
                    }
                }

                if let Some(ref s) = sink {
                    queued_len_thread.store(s.len(), Ordering::Relaxed);
                    let samples = played_samples.load(Ordering::Relaxed);
                    let denom = (active_sample_rate as u128) * (active_channels as u128);
                    let elapsed_ms = if denom > 0 {
                        ((samples as u128 * 1000) / denom) as u64
                    } else {
                        0
                    };
                    position_ms_thread
                        .store(base_pos_ms.saturating_add(elapsed_ms), Ordering::Relaxed);
                    if active_epoch != 0
                        && all_loaded_thread.load(Ordering::Relaxed)
                        && s.empty()
                        && !s.is_paused()
                    {
                        finished_thread.store(true, Ordering::SeqCst);
                        active_epoch = 0;
                    }
                } else {
                    queued_len_thread.store(0, Ordering::Relaxed);
                }
            }
        });

        Self {
            tx,
            epoch,
            queued_len,
            position_ms,
            all_loaded,
            finished,
        }
    }

    pub fn queued_len(&self) -> usize {
        self.queued_len.load(Ordering::Relaxed)
    }

    pub fn position_ms(&self) -> u64 {
        self.position_ms.load(Ordering::Relaxed)
    }

    pub fn take_finished(&self) -> bool {
        self.finished.swap(false, Ordering::SeqCst)
    }

    pub fn mark_all_loaded(&self, epoch: u64) {
        let _ = self.tx.send(AudioCmd::MarkAllLoaded { epoch });
    }

    pub fn next_epoch(&self) -> u64 {
        self.finished.store(false, Ordering::SeqCst);
        self.all_loaded.store(false, Ordering::Relaxed);
        self.epoch.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current_epoch(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    pub async fn start_with_decoded(
        &self,
        epoch: u64,
        decoded: SymphoniaSource,
        volume: f32,
        base_pos_ms: u64,
        all_loaded: bool,
    ) -> Result<(), String> {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        self.tx
            .send(AudioCmd::StartTrack {
                epoch,
                decoded,
                volume,
                base_pos_ms,
                all_loaded,
                reply: reply_tx,
            })
            .map_err(|_| "Аудиопоток остановлен".to_string())?;
        tokio::time::timeout(Duration::from_secs(5), reply_rx)
            .await
            .map_err(|_| "Таймаут запуска аудиопотока".to_string())?
            .map_err(|_| "Аудиопоток остановлен".to_string())?
    }

    pub fn append_decoded(&self, epoch: u64, decoded: SymphoniaSource) {
        let _ = self.tx.send(AudioCmd::AppendChunk { epoch, decoded });
    }

    pub fn pause(&self) {
        let _ = self.tx.send(AudioCmd::Pause);
    }

    pub fn resume(&self) {
        let _ = self.tx.send(AudioCmd::Resume);
    }

    pub fn stop(&self) {
        let _ = self.epoch.fetch_add(1, Ordering::SeqCst);
        let _ = self.tx.send(AudioCmd::Stop);
    }

    pub fn set_volume(&self, volume: f32) {
        let _ = self.tx.send(AudioCmd::SetVolume(volume));
    }
}

pub fn normalization_gain(loudness_db: Option<f32>) -> f32 {
    match loudness_db {
        Some(db) if db.is_finite() => 10_f32.powf(-db / 20.0).clamp(0.25, 1.0),
        _ => 0.90,
    }
}

pub fn effective_audio_volume(slider_value: f32, norm_gain: f32) -> f32 {
    let v = slider_value.clamp(0.0, 1.0);
    if v <= 0.001 {
        return 0.0;
    }
    (v.powf(2.2) * norm_gain).clamp(0.0, 1.0)
}

pub async fn play_cached_bytes(
    engine: AudioEngine,
    bytes: Vec<u8>,
    epoch: u64,
    effective_volume: f32,
    fallback_duration_ms: u64,
    need_loudness: bool,
) -> Result<(ActiveStreamSource, u64, Option<f32>), String> {
    let arc_bytes = Arc::new(bytes);
    let open_bytes = Arc::clone(&arc_bytes);
    let source_stream = tokio::task::spawn_blocking(move || SymphoniaSource::open(open_bytes, 0))
        .await
        .map_err(|e| format!("Ошибка потока декодирования: {e}"))??;
    if engine.current_epoch() != epoch {
        return Err("Прервано переключением трека".to_string());
    }
    let decoded_dur = source_stream.duration_ms();
    let measured = if need_loudness {
        let loud_bytes = Arc::clone(&arc_bytes);
        tokio::task::spawn_blocking(move || measure_bytes_loudness_db(loud_bytes))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    if engine.current_epoch() != epoch {
        return Err("Прервано переключением трека".to_string());
    }
    let dur = if decoded_dur > 0 {
        decoded_dur
    } else {
        fallback_duration_ms
    };
    engine
        .start_with_decoded(epoch, source_stream, effective_volume, 0, true)
        .await?;
    let source = ActiveStreamSource::Progressive {
        bytes: arc_bytes,
        duration_ms: dur,
    };
    Ok((source, dur, measured))
}

fn is_googlevideo_url(url: &str) -> bool {
    url.contains(".googlevideo.com/")
}

async fn fetch_chunk_with_retry(
    client: Client,
    url: String,
    user_agent: Option<String>,
    start: u64,
    end: u64,
) -> Result<(u64, Vec<u8>), String> {
    let expected = (end - start + 1) as usize;
    let chunk_url = crate::innertube::url_with_range(&url, start, end);
    let mut last_err = String::new();
    for _ in 0..2 {
        let mut req = client.get(&chunk_url).timeout(Duration::from_secs(15));
        if let Some(ref ua) = user_agent {
            req = req.header("User-Agent", ua.as_str());
        }
        match req.send().await {
            Ok(resp) => match resp.error_for_status() {
                Ok(ok_resp) => match ok_resp.bytes().await {
                    Ok(bytes) => {
                        if bytes.len() == expected {
                            return Ok((start, bytes.to_vec()));
                        }
                        last_err = format!(
                            "Чанк {start}-{end}: получено {} из {expected} байт",
                            bytes.len()
                        );
                    }
                    Err(e) => {
                        last_err = format!("Ошибка чтения чанка {start}-{end}: {e}");
                    }
                },
                Err(e) => {
                    last_err = format!("HTTP ошибка аудио: {e}");
                }
            },
            Err(e) => {
                last_err = format!("Ошибка загрузки чанка {start}-{end}: {e}");
            }
        }
    }
    Err(last_err)
}

pub(crate) async fn download_progressive_bytes(
    client: &Client,
    stream: &ResolvedRelayStream,
) -> Result<Vec<u8>, String> {
    let total = stream
        .content_length
        .or_else(|| crate::innertube::parse_clen_from_url(&stream.url));

    if is_googlevideo_url(&stream.url) {
        if let Some(total) = total.filter(|&n| n > 0 && n <= 128 * 1024 * 1024) {
            const CHUNK_SIZE: u64 = 512 * 1024;
            const CONCURRENCY: usize = 4;

            let sem = Arc::new(tokio::sync::Semaphore::new(CONCURRENCY));
            let mut join_set = tokio::task::JoinSet::new();
            let mut chunk_count = 0usize;
            let mut start = 0u64;
            while start < total {
                let end = (start + CHUNK_SIZE).min(total) - 1;
                let permit = sem
                    .clone()
                    .acquire_owned()
                    .await
                    .map_err(|_| "Семафор загрузки закрыт".to_string())?;
                let c = client.clone();
                let u = stream.url.clone();
                let ua = stream.user_agent.clone();
                join_set.spawn(async move {
                    let _permit = permit;
                    fetch_chunk_with_retry(c, u, ua, start, end).await
                });
                chunk_count += 1;
                start += CHUNK_SIZE;
            }

            let mut output = vec![0u8; total as usize];
            while let Some(joined) = join_set.join_next().await {
                let (offset, chunk_bytes) =
                    joined.map_err(|e| format!("Ошибка задачи загрузки: {e}"))??;
                let start_idx = offset as usize;
                let end_idx = start_idx + chunk_bytes.len();
                if end_idx > output.len() {
                    return Err("Чанк выходит за пределы длины потока".to_string());
                }
                output[start_idx..end_idx].copy_from_slice(&chunk_bytes);
            }

            logger::log(
                "stream",
                format!("Downloaded googlevideo {total} bytes in {chunk_count} chunks"),
            );
            return Ok(output);
        }
    }

    let mut req = client.get(&stream.url);
    if let Some(ref ua) = stream.user_agent {
        req = req.header("User-Agent", ua.as_str());
    }
    let bytes = req
        .send()
        .await
        .map_err(|e| format!("Ошибка загрузки аудио: {e}"))?
        .error_for_status()
        .map_err(|e| format!("HTTP ошибка аудио: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("Ошибка чтения потока: {e}"))?;
    Ok(bytes.to_vec())
}

pub async fn prepare_and_play(
    client: Client,
    engine: AudioEngine,
    stream: ResolvedRelayStream,
    epoch: u64,
    effective_volume: f32,
    fallback_duration_ms: u64,
    need_loudness: bool,
) -> Result<(ActiveStreamSource, u64, Option<f32>, Option<Arc<Vec<u8>>>), String> {
    logger::log(
        "stream",
        format!(
            "Start stream epoch={epoch} is_hls={} source={} url={}",
            stream.is_hls, stream.source, stream.url
        ),
    );
    if !stream.is_hls {
        let bytes = Arc::new(download_progressive_bytes(&client, &stream).await?);

        logger::log("stream", format!("Downloaded progressive {} bytes", bytes.len()));
        if engine.current_epoch() != epoch {
            return Err("Прервано переключением трека".to_string());
        }
        let temp_source = ActiveStreamSource::Progressive {
            bytes: Arc::clone(&bytes),
            duration_ms: fallback_duration_ms,
        };
        let (measured, decoded_dur) = play_from_source_inner(
            client,
            engine,
            &temp_source,
            epoch,
            0,
            effective_volume,
            need_loudness,
        )
        .await?;
        let dur = if decoded_dur > 0 {
            decoded_dur
        } else {
            fallback_duration_ms
        };
        let source = ActiveStreamSource::Progressive {
            bytes: Arc::clone(&bytes),
            duration_ms: dur,
        };
        return Ok((source, dur, measured, Some(bytes)));
    }

    let playlist = client
        .get(&stream.url)
        .send()
        .await
        .map_err(|e| format!("Ошибка загрузки HLS: {e}"))?
        .error_for_status()
        .map_err(|e| format!("HTTP ошибка HLS: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Ошибка чтения HLS: {e}"))?;

    let init_map_url = playlist.lines().find_map(|line| {
        let trimmed = line.trim();
        let rest = trimmed.strip_prefix("#EXT-X-MAP:")?;
        let uri_start = rest.find("URI=\"")? + 5;
        let uri_rest = &rest[uri_start..];
        let uri_end = uri_rest.find('"')?;
        Some(uri_rest[..uri_end].to_string())
    });

    let init_bytes: Option<Arc<Vec<u8>>> = if let Some(map_url) = init_map_url {
        let bytes = client
            .get(&map_url)
            .send()
            .await
            .map_err(|e| format!("Ошибка загрузки init.mp4: {e}"))?
            .error_for_status()
            .map_err(|e| format!("HTTP ошибка init.mp4: {e}"))?
            .bytes()
            .await
            .map_err(|e| format!("Ошибка чтения init.mp4: {e}"))?
            .to_vec();
        Some(Arc::new(bytes))
    } else {
        None
    };

    let mut segments: Vec<HlsSegment> = Vec::new();
    let mut cur_ms: u64 = 0;
    let mut pending_dur_ms: Option<u64> = None;

    for raw_line in playlist.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(extinf) = trimmed.strip_prefix("#EXTINF:") {
            let num_part = extinf.split(',').next().unwrap_or("").trim();
            if let Ok(sec) = num_part.parse::<f64>() {
                if sec.is_finite() && sec > 0.0 {
                    pending_dur_ms = Some((sec * 1000.0).round() as u64);
                }
            }
            continue;
        }
        if trimmed.starts_with('#') {
            continue;
        }
        let seg_dur = pending_dur_ms.take().unwrap_or(10_000);
        segments.push(HlsSegment {
            url: trimmed.to_string(),
            start_ms: cur_ms,
            duration_ms: seg_dur,
        });
        cur_ms = cur_ms.saturating_add(seg_dur);
    }

    if segments.is_empty() {
        return Err("HLS плейлист не содержит сегментов".to_string());
    }

    let total_duration_ms = if cur_ms > 0 { cur_ms } else { fallback_duration_ms };
    let source = ActiveStreamSource::Hls {
        init_bytes,
        segments,
        total_duration_ms,
    };

    let (measured, _) = play_from_source_inner(
        client,
        engine,
        &source,
        epoch,
        0,
        effective_volume,
        need_loudness,
    )
    .await?;
    let dur = source.duration_ms();
    Ok((source, dur, measured, None))
}

pub async fn play_from_source(
    client: Client,
    engine: AudioEngine,
    source: &ActiveStreamSource,
    epoch: u64,
    target_ms: u64,
    effective_volume: f32,
) -> Result<(), String> {
    let _ = play_from_source_inner(
        client,
        engine,
        source,
        epoch,
        target_ms,
        effective_volume,
        false,
    )
    .await?;
    Ok(())
}

async fn play_from_source_inner(
    client: Client,
    engine: AudioEngine,
    source: &ActiveStreamSource,
    epoch: u64,
    target_ms: u64,
    effective_volume: f32,
    need_loudness: bool,
) -> Result<(Option<f32>, u64), String> {
    match source {
        ActiveStreamSource::Progressive { bytes, .. } => {
            if engine.current_epoch() != epoch {
                return Ok((None, 0));
            }
            let open_bytes = Arc::clone(bytes);
            let source_stream =
                tokio::task::spawn_blocking(move || SymphoniaSource::open(open_bytes, target_ms))
                    .await
                    .map_err(|e| format!("Ошибка потока декодирования: {e}"))??;
            if engine.current_epoch() != epoch {
                return Ok((None, 0));
            }
            let dur = source_stream.duration_ms();
            let measured = if need_loudness && target_ms == 0 {
                let loud_bytes = Arc::clone(bytes);
                tokio::task::spawn_blocking(move || measure_bytes_loudness_db(loud_bytes))
                    .await
                    .ok()
                    .flatten()
            } else {
                None
            };
            if engine.current_epoch() != epoch {
                return Ok((None, 0));
            }
            engine
                .start_with_decoded(epoch, source_stream, effective_volume, target_ms, true)
                .await?;
            Ok((measured, dur))
        }
        ActiveStreamSource::Hls {
            init_bytes,
            segments,
            total_duration_ms,
        } => {
            if segments.is_empty() {
                return Err("HLS сегменты отсутствуют".to_string());
            }
            let start_idx = segments
                .iter()
                .position(|seg| target_ms < seg.start_ms.saturating_add(seg.duration_ms))
                .unwrap_or(segments.len() - 1);
            let skip_ms = target_ms.saturating_sub(segments[start_idx].start_ms);

            let first_seg = client
                .get(&segments[start_idx].url)
                .send()
                .await
                .map_err(|e| format!("Ошибка сегмента {start_idx}: {e}"))?
                .error_for_status()
                .map_err(|e| format!("HTTP ошибка сегмента {start_idx}: {e}"))?
                .bytes()
                .await
                .map_err(|e| format!("Ошибка чтения сегмента {start_idx}: {e}"))?;

            let mut first_bytes = Vec::with_capacity(
                init_bytes.as_ref().map_or(0, |b| b.len()) + first_seg.len(),
            );
            if let Some(ref init) = init_bytes {
                first_bytes.extend_from_slice(init);
            }
            first_bytes.extend_from_slice(&first_seg);

            logger::log(
                "stream",
                format!(
                    "HLS play idx={}/{} skip={}ms target={}ms init={}B seg={}B",
                    start_idx,
                    segments.len(),
                    skip_ms,
                    target_ms,
                    init_bytes.as_ref().map_or(0, |b| b.len()),
                    first_seg.len()
                ),
            );
            let first_arc = Arc::new(first_bytes);
            let open_arc = Arc::clone(&first_arc);
            let source_stream =
                tokio::task::spawn_blocking(move || SymphoniaSource::open(open_arc, skip_ms))
                    .await
                    .map_err(|e| format!("Ошибка потока декодирования: {e}"))??;
            if engine.current_epoch() != epoch {
                return Ok((None, 0));
            }
            let measured = if need_loudness && target_ms == 0 {
                let loud_arc = Arc::clone(&first_arc);
                tokio::task::spawn_blocking(move || measure_bytes_loudness_db(loud_arc))
                    .await
                    .ok()
                    .flatten()
            } else {
                None
            };
            if engine.current_epoch() != epoch {
                return Ok((None, 0));
            }
            let all_loaded = start_idx + 1 >= segments.len();
            engine
                .start_with_decoded(
                    epoch,
                    source_stream,
                    effective_volume,
                    target_ms,
                    all_loaded,
                )
                .await?;

            if !all_loaded {
                let rest: Vec<String> = segments[start_idx + 1..]
                    .iter()
                    .map(|s| s.url.clone())
                    .collect();
                let init_clone = init_bytes.clone();
                tokio::spawn(async move {
                    for seg_url in rest {
                        while engine.current_epoch() == epoch && engine.queued_len() >= 3 {
                            tokio::time::sleep(Duration::from_millis(200)).await;
                        }
                        if engine.current_epoch() != epoch {
                            return;
                        }
                        if let Ok(res) = client.get(&seg_url).send().await {
                            if let Ok(ok_res) = res.error_for_status() {
                                if let Ok(seg_bytes) = ok_res.bytes().await {
                                    if engine.current_epoch() != epoch {
                                        return;
                                    }
                                    let mut combined = Vec::with_capacity(
                                        init_clone.as_ref().map_or(0, |b| b.len()) + seg_bytes.len(),
                                    );
                                    if let Some(ref init) = init_clone {
                                        combined.extend_from_slice(init);
                                    }
                                    combined.extend_from_slice(&seg_bytes);
                                    let seg_arc = Arc::new(combined);
                                    if let Ok(Ok(seg_source)) =
                                        tokio::task::spawn_blocking(move || {
                                            SymphoniaSource::open(seg_arc, 0)
                                        })
                                        .await
                                    {
                                        if engine.current_epoch() != epoch {
                                            return;
                                        }
                                        engine.append_decoded(epoch, seg_source);
                                    }
                                }
                            }
                        }
                    }
                    if engine.current_epoch() == epoch {
                        engine.mark_all_loaded(epoch);
                    }
                });
            }

            Ok((measured, *total_duration_ms))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_choose_buffer_size() {
        let wide_range = cpal::SupportedBufferSize::Range {
            min: 0,
            max: u32::MAX,
        };
        assert!(matches!(
            choose_buffer_size(48_000, &wide_range),
            cpal::BufferSize::Fixed(7200)
        ));
        assert!(matches!(
            choose_buffer_size(44_100, &wide_range),
            cpal::BufferSize::Fixed(6615)
        ));

        let clamped_range = cpal::SupportedBufferSize::Range {
            min: 480,
            max: 4800,
        };
        assert!(matches!(
            choose_buffer_size(48_000, &clamped_range),
            cpal::BufferSize::Fixed(4800)
        ));

        assert!(matches!(
            choose_buffer_size(48_000, &cpal::SupportedBufferSize::Unknown),
            cpal::BufferSize::Fixed(7200)
        ));

        let bad_range = cpal::SupportedBufferSize::Range { min: 100, max: 50 };
        assert!(matches!(
            choose_buffer_size(48_000, &bad_range),
            cpal::BufferSize::Default
        ));
        assert!(matches!(
            choose_buffer_size(0, &wide_range),
            cpal::BufferSize::Default
        ));
    }

    #[test]
    fn test_audio_output_init_and_boost() {
        let host = cpal::default_host();
        if host.default_output_device().is_none() {
            println!("No default output device available; skipping hardware WASAPI check");
            return;
        }

        let output = AudioOutput::try_default().expect("AudioOutput::try_default should succeed");
        let mut flags = 0u8;
        for _ in 0..25 {
            flags = output.boost_flags.load(Ordering::Acquire);
            if (flags & BOOST_DONE) != 0 {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }

        for line in logger::snapshot() {
            println!("{line}");
        }
        println!("Boost status: {}", format_boost_flags(flags));

        #[cfg(windows)]
        {
            assert_ne!(
                flags & BOOST_DONE,
                0,
                "WASAPI audio callback should fire within 500ms"
            );
            assert_ne!(
                flags & BOOST_TIME_CRITICAL_OK,
                0,
                "SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) failed"
            );
        }
    }

    #[test]
    fn test_streaming_symphonia_wav_and_loudness() {
        let sample_rate = 44_100_u32;
        let channels = 2_u16;
        let frames = sample_rate as usize * 2;
        let total_samples = frames * channels as usize;
        let mut pcm_i16 = Vec::with_capacity(total_samples);
        let mut pcm_f32 = Vec::with_capacity(total_samples);

        for i in 0..frames {
            let t = (i as f32) / (sample_rate as f32);
            let s = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.4;
            let q = (s * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
            let sf = (q as f32) / 32768.0;
            for _ in 0..channels {
                pcm_i16.push(q);
                pcm_f32.push(sf);
            }
        }

        let data_bytes_len = (pcm_i16.len() * 2) as u32;
        let mut wav = Vec::with_capacity(44 + data_bytes_len as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes_len).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        let byte_rate = sample_rate * channels as u32 * 2;
        wav.extend_from_slice(&byte_rate.to_le_bytes());
        let block_align = channels * 2;
        wav.extend_from_slice(&block_align.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes_len.to_le_bytes());
        for s in pcm_i16 {
            wav.extend_from_slice(&s.to_le_bytes());
        }

        let wav_arc = Arc::new(wav);
        let src = SymphoniaSource::open(Arc::clone(&wav_arc), 0).expect("open WAV at 0ms");
        assert_eq!(src.sample_rate(), sample_rate);
        assert_eq!(src.channels(), channels);
        assert_eq!(src.duration_ms(), 2000);
        let streamed_count = src.count();
        assert_eq!(streamed_count, total_samples);

        let seek_src =
            SymphoniaSource::open(Arc::clone(&wav_arc), 1000).expect("open WAV at 1000ms");
        let seek_count = seek_src.count();
        let expected_half = sample_rate as usize * channels as usize;
        let diff = seek_count.abs_diff(expected_half);
        assert!(
            diff <= expected_half / 10,
            "seek_count={seek_count} expected ~{expected_half} (diff={diff})"
        );

        let expected_db = measure_samples_loudness_db(&pcm_f32, sample_rate, channels)
            .expect("samples loudness");
        let streamed_db = measure_bytes_loudness_db(wav_arc).expect("bytes loudness");
        assert!(
            (expected_db - streamed_db).abs() < 0.05,
            "loudness mismatch: expected={expected_db}, streamed={streamed_db}"
        );
    }
}
