#[cfg(feature = "desktop-audio")]
use rodio::Source;
use std::io::Cursor;
#[cfg(feature = "desktop-audio")]
use std::io::{self, Read, Seek, SeekFrom};
#[cfg(feature = "desktop-audio")]
use std::sync::{Condvar, Mutex};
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
use symphonia::core::io::{MediaSource, MediaSourceStream};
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

fn probe_media_source(
    media: Box<dyn MediaSource>,
    is_mp4: bool,
) -> Result<(Box<dyn FormatReader>, u32, Box<dyn Decoder>, CodecParameters), String> {
    let mut hint = Hint::new();
    if is_mp4 {
        hint.with_extension("mp4");
    }

    let mss = MediaSourceStream::new(media, Default::default());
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

pub(super) fn probe_audio_bytes(
    bytes: Arc<Vec<u8>>,
) -> Result<(Box<dyn FormatReader>, u32, Box<dyn Decoder>, CodecParameters), String> {
    let is_mp4 = bytes.len() >= 8 && &bytes[4..8] == b"ftyp";
    probe_media_source(Box::new(Cursor::new(SharedBytes(bytes))), is_mp4)
}

#[cfg(feature = "desktop-audio")]
mod desktop {
    use super::*;

    struct ProgressiveState {
        data: Vec<u8>,
        finished: bool,
        cancelled: bool,
        error: Option<String>,
    }

    pub struct ProgressiveBuffer {
        total_len: u64,
        state: Mutex<ProgressiveState>,
        cond: Condvar,
    }

    impl std::fmt::Debug for ProgressiveBuffer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            let (loaded, finished, has_error) = self
                .state
                .lock()
                .map(|g| (g.data.len(), g.finished, g.error.is_some()))
                .unwrap_or((0, false, false));
            f.debug_struct("ProgressiveBuffer")
                .field("total_len", &self.total_len)
                .field("loaded", &loaded)
                .field("finished", &finished)
                .field("has_error", &has_error)
                .finish()
        }
    }

    impl ProgressiveBuffer {
        pub fn new(total_len: u64) -> Arc<Self> {
            let cap = total_len.min(128 * 1024 * 1024) as usize;
            Arc::new(Self {
                total_len,
                state: Mutex::new(ProgressiveState {
                    data: Vec::with_capacity(cap),
                    finished: false,
                    cancelled: false,
                    error: None,
                }),
                cond: Condvar::new(),
            })
        }

        pub fn append(&self, bytes: &[u8]) {
            if bytes.is_empty() {
                return;
            }
            if let Ok(mut guard) = self.state.lock() {
                guard.data.extend_from_slice(bytes);
                self.cond.notify_all();
            }
        }

        pub fn finish(&self) {
            if let Ok(mut guard) = self.state.lock() {
                guard.finished = true;
                self.cond.notify_all();
            }
        }

        pub fn fail(&self, err: String) {
            if let Ok(mut guard) = self.state.lock() {
                guard.error = Some(err);
                self.cond.notify_all();
            }
        }

        pub fn cancel(&self) {
            if let Ok(mut guard) = self.state.lock() {
                guard.cancelled = true;
                self.cond.notify_all();
            }
        }

        pub fn total_len(&self) -> u64 {
            self.total_len
        }

        pub fn loaded_len(&self) -> usize {
            self.state.lock().map(|g| g.data.len()).unwrap_or(0)
        }

        pub fn is_mp4(&self) -> bool {
            self.state
                .lock()
                .map(|g| g.data.len() >= 8 && &g.data[4..8] == b"ftyp")
                .unwrap_or(false)
        }

        pub fn is_finished(&self) -> bool {
            self.state.lock().map(|g| g.finished).unwrap_or(false)
        }

        pub fn complete_bytes(&self) -> Option<Arc<Vec<u8>>> {
            let guard = self.state.lock().ok()?;
            if guard.finished && guard.error.is_none() && !guard.cancelled {
                Some(Arc::new(guard.data.clone()))
            } else {
                None
            }
        }
    }

    pub struct ProgressiveReader {
        buf: Arc<ProgressiveBuffer>,
        pos: u64,
        seekable: bool,
    }

    impl ProgressiveReader {
        pub fn new(buf: Arc<ProgressiveBuffer>, seekable: bool) -> Self {
            Self {
                buf,
                pos: 0,
                seekable,
            }
        }
    }

    impl Read for ProgressiveReader {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if out.is_empty() {
                return Ok(0);
            }
            let mut guard = self
                .buf
                .state
                .lock()
                .map_err(|_| io::Error::new(io::ErrorKind::Other, "progressive lock poisoned"))?;
            loop {
                let pos = self.pos as usize;
                if pos < guard.data.len() {
                    let avail = guard.data.len() - pos;
                    let n = avail.min(out.len());
                    out[..n].copy_from_slice(&guard.data[pos..pos + n]);
                    self.pos += n as u64;
                    return Ok(n);
                }
                if let Some(ref err) = guard.error {
                    return Err(io::Error::new(io::ErrorKind::Other, err.clone()));
                }
                if guard.finished || guard.cancelled {
                    return Ok(0);
                }
                guard = self.buf.cond.wait(guard).map_err(|_| {
                    io::Error::new(io::ErrorKind::Other, "progressive condvar poisoned")
                })?;
            }
        }
    }

    impl Seek for ProgressiveReader {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            let total = self.buf.total_len as i128;
            let next = match pos {
                SeekFrom::Start(n) => n as i128,
                SeekFrom::Current(d) => self.pos as i128 + d as i128,
                SeekFrom::End(d) => total + d as i128,
            };
            if next < 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid seek to negative position",
                ));
            }
            self.pos = next as u64;
            Ok(self.pos)
        }
    }

    impl MediaSource for ProgressiveReader {
        fn is_seekable(&self) -> bool {
            self.seekable
        }

        fn byte_len(&self) -> Option<u64> {
            if self.buf.total_len > 0 {
                Some(self.buf.total_len)
            } else {
                None
            }
        }
    }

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
        let len = bytes.len();
        let is_mp4 = bytes.len() >= 8 && &bytes[4..8] == b"ftyp";
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            Self::open_media_inner(
                Box::new(Cursor::new(SharedBytes(bytes))),
                is_mp4,
                len,
                skip_ms,
            )
        }));
        Self::unwrap_open_panic(result)
    }

    pub fn open_progressive(buf: Arc<ProgressiveBuffer>, skip_ms: u64) -> Result<Self, String> {
        if let Some(bytes) = buf.complete_bytes() {
            return Self::open(bytes, skip_ms);
        }
        let len = buf.total_len() as usize;
        let is_mp4 = buf.is_mp4();
        // When starting live from offset 0 before EOF, mark the stream unseekable so
        // symphonia-format-isomp4 stops scanning atoms right after moov/sidx instead of
        // blocking until the entire file finishes downloading. Seeks/finished streams keep full seeking.
        let seekable = skip_ms > 0 || buf.is_finished();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            Self::open_media_inner(
                Box::new(ProgressiveReader::new(buf, seekable)),
                is_mp4,
                len,
                skip_ms,
            )
        }));
        Self::unwrap_open_panic(result)
    }

    fn unwrap_open_panic(
        result: std::thread::Result<Result<Self, String>>,
    ) -> Result<Self, String> {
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

    fn open_media_inner(
        media: Box<dyn MediaSource>,
        is_mp4: bool,
        len: usize,
        skip_ms: u64,
    ) -> Result<Self, String> {
        let (mut format, track_id, mut decoder, codec_params) =
            probe_media_source(media, is_mp4)
                .map_err(|e| format!("{e} (len={len}, mp4={is_mp4})"))?;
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
pub use desktop::{ProgressiveBuffer, SymphoniaSource};

#[cfg(all(test, feature = "desktop-audio"))]
mod tests {
    use super::desktop::{ProgressiveBuffer, ProgressiveReader};
    use std::io::{Read, Seek, SeekFrom};
    use std::thread;

    #[test]
    fn progressive_reader_waits_for_appended_bytes_and_seeks() {
        let buf = ProgressiveBuffer::new(10);
        buf.append(b"hello");
        let buf_writer = std::sync::Arc::clone(&buf);
        let handle = thread::spawn(move || {
            thread::sleep(std::time::Duration::from_millis(20));
            buf_writer.append(b"world");
            buf_writer.finish();
        });

        let mut reader = ProgressiveReader::new(std::sync::Arc::clone(&buf), true);
        let mut out = Vec::new();
        reader.read_to_end(&mut out).expect("read_to_end");
        assert_eq!(&out, b"helloworld");

        reader.seek(SeekFrom::Start(5)).expect("seek");
        let mut tail = [0u8; 5];
        reader.read_exact(&mut tail).expect("read tail");
        assert_eq!(&tail, b"world");
        handle.join().expect("writer join");
        assert_eq!(buf.complete_bytes().unwrap().as_slice(), b"helloworld");
    }

    #[test]
    fn progressive_reader_propagates_failure() {
        let buf = ProgressiveBuffer::new(10);
        buf.append(b"abc");
        let mut reader = ProgressiveReader::new(std::sync::Arc::clone(&buf), true);
        let mut first = [0u8; 3];
        reader.read_exact(&mut first).expect("first chunk");
        assert_eq!(&first, b"abc");

        buf.fail("HTTP 403".to_string());
        let mut rest = [0u8; 4];
        let err = reader.read(&mut rest).expect_err("expected failure");
        assert!(err.to_string().contains("403"));
        assert!(buf.complete_bytes().is_none());
    }
}
