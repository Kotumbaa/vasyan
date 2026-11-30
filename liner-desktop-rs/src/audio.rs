use crate::logger;
use crate::models::ResolvedRelayStream;
use reqwest::Client;
use rodio::{Decoder, OutputStream, Sink};
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

enum AudioCmd {
    StartTrack {
        epoch: u64,
        first_chunk: Vec<u8>,
        volume: f32,
        reply: mpsc::Sender<Result<(), String>>,
    },
    AppendChunk {
        epoch: u64,
        chunk: Vec<u8>,
    },
    Pause,
    Resume,
    Stop,
    SetVolume(f32),
}

fn decode_chunk(bytes: Vec<u8>) -> Result<Decoder<Cursor<Vec<u8>>>, String> {
    let len = bytes.len();
    let head: Vec<String> = bytes.iter().take(12).map(|b| format!("{b:02X}")).collect();
    match Decoder::new(Cursor::new(bytes.clone())) {
        Ok(src) => Ok(src),
        Err(e1) => match Decoder::new_mp4(Cursor::new(bytes), rodio::decoder::Mp4Type::Mp4) {
            Ok(src) => Ok(src),
            Err(e2) => Err(format!(
                "Decoder failed (len={len}, head={}): auto={e1}; mp4={e2}",
                head.join(" ")
            )),
        },
    }
}

#[derive(Clone)]
pub struct AudioEngine {
    tx: mpsc::Sender<AudioCmd>,
    epoch: Arc<AtomicU64>,
    queued_len: Arc<AtomicUsize>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let epoch = Arc::new(AtomicU64::new(0));
        let queued_len = Arc::new(AtomicUsize::new(0));
        let queued_len_thread = Arc::clone(&queued_len);

        thread::spawn(move || {
            let (_stream, stream_handle) = match OutputStream::try_default() {
                Ok(pair) => {
                    logger::log("audio", "Audio OutputStream initialized OK");
                    pair
                }
                Err(e) => {
                    logger::log("audio", format!("OutputStream::try_default FAILED: {e}"));
                    while let Ok(cmd) = rx.recv() {
                        if let AudioCmd::StartTrack { reply, .. } = cmd {
                            let _ = reply.send(Err(format!("Аудиоустройство недоступно: {e}")));
                        }
                    }
                    return;
                }
            };
            let mut sink: Option<Sink> = None;
            let mut active_epoch: u64 = 0;

            loop {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(cmd) => match cmd {
                        AudioCmd::StartTrack {
                            epoch,
                            first_chunk,
                            volume,
                            reply,
                        } => {
                            if let Some(old) = sink.take() {
                                old.stop();
                            }
                            active_epoch = epoch;
                            match Sink::try_new(&stream_handle) {
                                Ok(new_sink) => {
                                    new_sink.set_volume(volume.clamp(0.0, 1.0));
                                    match decode_chunk(first_chunk) {
                                        Ok(src) => {
                                            new_sink.append(src);
                                            new_sink.play();
                                            queued_len_thread
                                                .store(new_sink.len(), Ordering::Relaxed);
                                            logger::log(
                                                "audio",
                                                format!(
                                                    "Sink playing epoch={epoch} vol={:.2} queue={}",
                                                    volume,
                                                    new_sink.len()
                                                ),
                                            );
                                            sink = Some(new_sink);
                                            let _ = reply.send(Ok(()));
                                        }
                                        Err(err) => {
                                            logger::log("audio", &err);
                                            let _ = reply.send(Err(err));
                                        }
                                    }
                                }
                                Err(e) => {
                                    let msg = format!("Sink::try_new failed: {e}");
                                    logger::log("audio", &msg);
                                    let _ = reply.send(Err(msg));
                                }
                            }
                        }
                        AudioCmd::AppendChunk { epoch, chunk } => {
                            if epoch != active_epoch {
                                continue;
                            }
                            if let Some(ref s) = sink {
                                match decode_chunk(chunk) {
                                    Ok(src) => {
                                        s.append(src);
                                        queued_len_thread.store(s.len(), Ordering::Relaxed);
                                    }
                                    Err(err) => {
                                        logger::log("audio", format!("AppendChunk err: {err}"));
                                    }
                                }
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
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let len = sink.as_ref().map(|s| s.len()).unwrap_or(0);
                        queued_len_thread.store(len, Ordering::Relaxed);
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });

        Self {
            tx,
            epoch,
            queued_len,
        }
    }

    pub fn queued_len(&self) -> usize {
        self.queued_len.load(Ordering::Relaxed)
    }

    pub fn next_epoch(&self) -> u64 {
        self.epoch.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current_epoch(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    pub fn start_with_chunk(
        &self,
        epoch: u64,
        first_chunk: Vec<u8>,
        volume: f32,
    ) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(AudioCmd::StartTrack {
                epoch,
                first_chunk,
                volume,
                reply: reply_tx,
            })
            .map_err(|_| "Аудиопоток остановлен".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Таймаут запуска декодера".to_string())?
    }

    pub fn append_chunk(&self, epoch: u64, chunk: Vec<u8>) {
        let _ = self.tx.send(AudioCmd::AppendChunk { epoch, chunk });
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

pub async fn stream_into_engine(
    client: Client,
    engine: AudioEngine,
    stream: ResolvedRelayStream,
    epoch: u64,
    effective_volume: f32,
) -> Result<(), String> {
    logger::log(
        "stream",
        format!(
            "Start stream epoch={epoch} is_hls={} source={} url={}",
            stream.is_hls, stream.source, stream.url
        ),
    );
    if !stream.is_hls {
        let bytes = client
            .get(&stream.url)
            .send()
            .await
            .map_err(|e| format!("Ошибка загрузки аудио: {e}"))?
            .error_for_status()
            .map_err(|e| format!("HTTP ошибка аудио: {e}"))?
            .bytes()
            .await
            .map_err(|e| format!("Ошибка чтения потока: {e}"))?
            .to_vec();

        logger::log("stream", format!("Downloaded progressive {} bytes", bytes.len()));
        if engine.current_epoch() != epoch {
            return Ok(());
        }
        return engine.start_with_chunk(epoch, bytes, effective_volume);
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

    let init_bytes: Option<Vec<u8>> = if let Some(map_url) = init_map_url {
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
        Some(bytes)
    } else {
        None
    };

    let segments: Vec<String> = playlist
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.to_string())
        .collect();

    if segments.is_empty() {
        return Err("HLS плейлист не содержит сегментов".to_string());
    }

    let first_seg = client
        .get(&segments[0])
        .send()
        .await
        .map_err(|e| format!("Ошибка сегмента 0: {e}"))?
        .error_for_status()
        .map_err(|e| format!("HTTP ошибка сегмента 0: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("Ошибка чтения сегмента 0: {e}"))?;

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
            "HLS ready: init={} bytes, seg0={} bytes, total_segs={}",
            init_bytes.as_ref().map_or(0, |b| b.len()),
            first_seg.len(),
            segments.len()
        ),
    );
    if engine.current_epoch() != epoch {
        return Ok(());
    }
    engine.start_with_chunk(epoch, first_bytes, effective_volume)?;

    let rest = segments.into_iter().skip(1).collect::<Vec<_>>();
    tokio::spawn(async move {
        for seg_url in rest {
            while engine.current_epoch() == epoch && engine.queued_len() >= 2 {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            if engine.current_epoch() != epoch {
                break;
            }
            if let Ok(res) = client.get(&seg_url).send().await {
                if let Ok(ok_res) = res.error_for_status() {
                    if let Ok(seg_bytes) = ok_res.bytes().await {
                        if engine.current_epoch() != epoch {
                            break;
                        }
                        let mut combined = Vec::with_capacity(
                            init_bytes.as_ref().map_or(0, |b| b.len()) + seg_bytes.len(),
                        );
                        if let Some(ref init) = init_bytes {
                            combined.extend_from_slice(init);
                        }
                        combined.extend_from_slice(&seg_bytes);
                        engine.append_chunk(epoch, combined);
                    }
                }
            }
        }
    });

    Ok(())
}
