use super::decoder::{CountingSource, SymphoniaSource};
use super::output::{format_boost_flags, AudioOutput, BOOST_DONE};
use crate::logger;
use rodio::{Sink, Source};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;
pub(crate) struct FadeInSource<S> {
    inner: S,
    ramp_samples: u64,
    done_samples: u64,
    first_sample: Option<tokio::sync::oneshot::Sender<std::time::Instant>>,
}

impl<S: Source<Item = f32>> FadeInSource<S> {
    pub(crate) fn new(inner: S, fade_in_ms: u16) -> Self {
        let ramp_samples = if fade_in_ms == 0 {
            0
        } else {
            let sr = inner.sample_rate().max(1) as u64;
            let ch = inner.channels().max(1) as u64;
            (sr * ch * (fade_in_ms as u64)) / 1000
        };
        Self {
            inner,
            ramp_samples,
            done_samples: 0,
            first_sample: None,
        }
    }
}

impl<S: Source<Item = f32>> Iterator for FadeInSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        let sample = self.inner.next()?;
        if let Some(tx) = self.first_sample.take() {
            let _ = tx.send(std::time::Instant::now());
        }
        if self.done_samples < self.ramp_samples {
            let t = self.done_samples as f32 / self.ramp_samples as f32;
            self.done_samples += 1;
            // Smooth ease-out fade curve to avoid clicks during track handoff.
            let gain = t * (2.0 - t);
            Some(sample * gain)
        } else {
            Some(sample)
        }
    }
}

impl<S: Source<Item = f32>> Source for FadeInSource<S> {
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

#[test]
fn first_sample_is_reported_only_after_read() {
    let (sender, mut receiver) = tokio::sync::oneshot::channel();
    let mut source = FadeInSource::new(rodio::buffer::SamplesBuffer::new(1, 44100, vec![0.5, 0.25]), 0);
    source.first_sample = Some(sender);
    assert!(receiver.try_recv().is_err());
    let start = std::time::Instant::now();
    assert_eq!(source.next(), Some(0.5));
    assert!(receiver.try_recv().unwrap() >= start);
    assert!(source.first_sample.is_none());
    assert_eq!(source.next(), Some(0.25));
}

enum AudioCmd {
    ObserveStart(u64, tokio::sync::oneshot::Sender<std::time::Instant>),
    StartTrack {
        epoch: u64,
        decoded: SymphoniaSource,
        volume: f32,
        base_pos_ms: u64,
        all_loaded: bool,
        auto_play: bool,
        fade_in_ms: u16,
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

#[derive(Clone)]
pub struct AudioEngine {
    tx: mpsc::Sender<AudioCmd>,
    epoch: Arc<AtomicU64>,
    track_gen: Arc<AtomicU64>,
    queued_len: Arc<AtomicUsize>,
    position_ms: Arc<AtomicU64>,
    all_loaded: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let epoch = Arc::new(AtomicU64::new(0));
        let track_gen = Arc::new(AtomicU64::new(0));
        let queued_len = Arc::new(AtomicUsize::new(0));
        let position_ms = Arc::new(AtomicU64::new(0));
        let all_loaded = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));

        let queued_len_thread = Arc::clone(&queued_len);
        let position_ms_thread = Arc::clone(&position_ms);
        let all_loaded_thread = Arc::clone(&all_loaded);
        let finished_thread = Arc::clone(&finished);
        #[cfg(target_os = "macos")]
        let current_epoch = Arc::clone(&epoch);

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
            let mut observer = None;
            let mut active_epoch: u64 = 0;
            let mut base_pos_ms: u64 = 0;
            let mut played_samples = Arc::new(AtomicU64::new(0));
            let mut tail: Option<(Sink, f32, std::time::Instant, u16)> = None;
            let mut active_sample_rate: u32 = 44_100;
            let mut active_channels: u16 = 2;

            loop {
                let is_idle = sink.as_ref().map_or(true, |s| s.is_paused());
                let recv_res = if is_idle {
                    rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                } else {
                    rx.recv_timeout(Duration::from_millis(if tail.is_some() { 16 } else { 100 }))
                };
                match recv_res {
                    Ok(cmd) => match cmd {
                        AudioCmd::ObserveStart(epoch, sender) => observer = Some((epoch, sender)),
                        AudioCmd::StartTrack {
                            epoch,
                            decoded,
                            volume,
                            base_pos_ms: start_base_ms,
                            all_loaded: start_all_loaded,
                            auto_play,
                            fade_in_ms,
                            reply,
                        } => {
                            // A sleep timer can cancel a start already queued for the audio thread.
                            #[cfg(target_os = "macos")]
                            if epoch != current_epoch.load(Ordering::SeqCst) {
                                let _ = reply.send(Err("Запуск отменён".to_owned()));
                                continue;
                            }
                            tail = None;
                            if let Some(old) = sink.take() {
                                if fade_in_ms >= 400 && auto_play && !old.is_paused() && !old.empty() {
                                    let gain = old.volume();
                                    tail = Some((old, gain, std::time::Instant::now(), fade_in_ms));
                                } else {
                                    old.stop();
                                }
                            }
                            // The outgoing decoder continues counting until the end of the fade.
                            played_samples = Arc::new(AtomicU64::new(0));
                            active_epoch = epoch;
                            base_pos_ms = start_base_ms;
                            active_sample_rate = decoded.sample_rate().max(1);
                            active_channels = decoded.channels().max(1);
                            position_ms_thread.store(base_pos_ms, Ordering::Relaxed);
                            all_loaded_thread.store(start_all_loaded, Ordering::Relaxed);
                            finished_thread.store(false, Ordering::SeqCst);

                            let new_sink = output.new_sink();
                            new_sink.set_volume(volume.clamp(0.0, 2.0));
                            let counting =
                                CountingSource::new(decoded, Arc::clone(&played_samples));
                            let mut source = FadeInSource::new(counting, fade_in_ms);
                            if observer.as_ref().is_some_and(|(id, _)| *id == epoch) {
                                source.first_sample = observer.take().map(|(_, sender)| sender);
                            }
                            new_sink.append(source);
                            if auto_play {
                                new_sink.play();
                            } else {
                                new_sink.pause();
                            }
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
                            tail = None;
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
                            tail = None;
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
                            if let Some((_, gain, _, _)) = &mut tail {
                                *gain = gain.min(vol.max(0.0));
                            }
                            if let Some(ref s) = sink {
                                s.set_volume(vol.clamp(0.0, 2.0));
                            }
                        }
                    },
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }

                if let Some((old, gain, start, ms)) = &tail {
                    let progress = start.elapsed().as_secs_f32() * 1000.0 / f32::from(*ms);
                    old.set_volume(*gain * (1.0 - progress).max(0.0));
                    if progress >= 1.0 || old.empty() { tail = None; }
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
            track_gen,
            queued_len,
            position_ms,
            all_loaded,
            finished,
        }
    }

    pub fn fully_queued(&self) -> bool {
        self.all_loaded.load(Ordering::Acquire)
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

    pub fn observe_start(&self, epoch: u64) -> tokio::sync::oneshot::Receiver<std::time::Instant> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let _ = self.tx.send(AudioCmd::ObserveStart(epoch, sender));
        receiver
    }

    pub fn next_epoch(&self) -> u64 {
        self.finished.store(false, Ordering::SeqCst);
        self.all_loaded.store(false, Ordering::Relaxed);
        self.epoch.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Bumps both the playback epoch and the active track generation so background
    /// progressive downloads cancel on track switches/logout, but NOT on seeks.
    pub fn next_track_epoch(&self) -> u64 {
        self.track_gen.fetch_add(1, Ordering::SeqCst);
        self.next_epoch()
    }

    pub fn current_track_gen(&self) -> u64 {
        self.track_gen.load(Ordering::SeqCst)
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
        self.start_with_decoded_mode(epoch, decoded, volume, base_pos_ms, all_loaded, true)
            .await
    }

    pub async fn start_with_decoded_mode(
        &self,
        epoch: u64,
        decoded: SymphoniaSource,
        volume: f32,
        base_pos_ms: u64,
        all_loaded: bool,
        auto_play: bool,
    ) -> Result<(), String> {
        self.start_with_decoded_fade(
            epoch,
            decoded,
            volume,
            base_pos_ms,
            all_loaded,
            auto_play,
            0,
        )
        .await
    }

    pub async fn start_with_decoded_fade(
        &self,
        epoch: u64,
        decoded: SymphoniaSource,
        volume: f32,
        base_pos_ms: u64,
        all_loaded: bool,
        auto_play: bool,
        fade_in_ms: u16,
    ) -> Result<(), String> {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        self.tx
            .send(AudioCmd::StartTrack {
                epoch,
                decoded,
                volume,
                base_pos_ms,
                all_loaded,
                auto_play,
                fade_in_ms,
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
