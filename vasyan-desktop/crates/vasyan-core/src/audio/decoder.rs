#[cfg(feature = "desktop-audio")]
use rodio::Source;
use std::io::Cursor;
#[cfg(feature = "desktop-audio")]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
#[cfg(feature = "desktop-audio")]
use std::time::Duration;
#[cfg(feature = "desktop-audio")]
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CodecParameters, Decoder, DecoderOptions, CODEC_TYPE_NULL};
#[cfg(feature = "desktop-audio")]
use symphonia::core::errors::Error as SymphoniaError;
#[cfg(feature = "desktop-audio")]
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
#[cfg(not(feature = "desktop-audio"))]
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
#[cfg(feature = "desktop-audio")]
use symphonia::core::units::Time;

pub(super) struct SharedBytes(pub(super) Arc<Vec<u8>>);

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        self.0.as_slice()
    }
}

pub(super) fn probe_audio_bytes(
    bytes: Arc<Vec<u8>>,
) -> Result<(Box<dyn FormatReader>, u32, Box<dyn Decoder>, CodecParameters), String> {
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
        .map_err(|e| format!("Symphonia probe: {e}"))?;

    let format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| "В потоке нет аудиодорожки".to_string())?;
    let track_id = track.id;
    let codec_params = track.codec_params.clone();
    let decoder = symphonia::default::get_codecs()
        .make(&codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Symphonia decoder: {e}"))?;

    Ok((format, track_id, decoder, codec_params))
}
#[cfg(feature = "desktop-audio")]
mod desktop {
    use super::*;

pub struct CountingSource {
    inner: SymphoniaSource,
    played_samples: Arc<AtomicU64>,
    local_samples: u64,
}

impl CountingSource {
    pub fn new(inner: SymphoniaSource, played_samples: Arc<AtomicU64>) -> Self {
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
        let (mut format, track_id, mut decoder, codec_params) =
            probe_audio_bytes(bytes).map_err(|e| format!("{e} (len={len}, mp4={is_mp4})"))?;
        let time_base = codec_params.time_base;
        let duration_ms = estimate_duration_ms(&codec_params);
        let sample_rate = codec_params.sample_rate.unwrap_or(44_100);
        let channels = codec_params
            .channels
            .map(|c| c.count() as u16)
            .unwrap_or(2);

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
}

#[cfg(feature = "desktop-audio")]
pub(super) use desktop::CountingSource;
#[cfg(feature = "desktop-audio")]
pub use desktop::SymphoniaSource;
