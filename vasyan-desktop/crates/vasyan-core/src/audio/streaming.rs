use super::decoder::{ProgressiveBuffer, SymphoniaSource};
use super::engine::AudioEngine;
use super::loudness::measure_bytes_loudness_db;
use crate::logger;
use crate::models::ResolvedRelayStream;
use crate::recording::check_duration;
use reqwest::Client;
use std::sync::Arc;
use std::time::Duration;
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
    ProgressiveLive {
        buffer: Arc<ProgressiveBuffer>,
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
            ActiveStreamSource::Progressive { duration_ms, .. }
            | ActiveStreamSource::ProgressiveLive { duration_ms, .. } => *duration_ms,
            ActiveStreamSource::Hls {
                total_duration_ms, ..
            } => *total_duration_ms,
        }
    }
}

pub async fn play_cached_bytes(
    engine: AudioEngine,
    bytes: Vec<u8>,
    epoch: u64,
    effective_volume: f32,
    fallback_duration_ms: u64,
    need_loudness: bool,
) -> Result<(ActiveStreamSource, u64, Option<f32>), String> {
    play_cached_bytes_fade(
        engine,
        bytes,
        epoch,
        effective_volume,
        fallback_duration_ms,
        need_loudness,
        0,
    )
    .await
}

pub async fn play_cached_bytes_fade(
    engine: AudioEngine,
    bytes: Vec<u8>,
    epoch: u64,
    effective_volume: f32,
    fallback_duration_ms: u64,
    need_loudness: bool,
    fade_in_ms: u16,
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
    check_duration(fallback_duration_ms, decoded_dur)?;
    let dur = if decoded_dur > 0 {
        decoded_dur
    } else {
        fallback_duration_ms
    };
    // Start audio output BEFORE loudness scanning so first sound isn't delayed by BS.1770 analysis.
    engine
        .start_with_decoded_fade(epoch, source_stream, effective_volume, 0, true, true, fade_in_ms)
        .await?;
    let measured = if need_loudness && engine.current_epoch() == epoch {
        let loud_bytes = Arc::clone(&arc_bytes);
        tokio::task::spawn_blocking(move || measure_bytes_loudness_db(loud_bytes))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let source = ActiveStreamSource::Progressive {
        bytes: arc_bytes,
        duration_ms: dur,
    };
    Ok((source, dur, measured))
}

fn ordered_chunk_ranges(total: u64, chunk_size: u64) -> Vec<(u64, u64)> {
    let mut ranges = Vec::new();
    let mut start = 0u64;
    while start < total {
        let end = (start + chunk_size).min(total) - 1;
        ranges.push((start, end));
        start = end + 1;
    }
    if ranges.len() >= 2 {
        ranges.swap(0, 1);
    }
    ranges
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
    for attempt in 0..2 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        let mut req = client.get(&chunk_url).timeout(Duration::from_secs(15));
        if let Some(ref ua) = user_agent {
            req = req.header("User-Agent", ua.as_str());
        }
        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                if start == 0 || !status.is_success() {
                    crate::innertube::log_route("googlevideo-download", &resp);
                }
                if matches!(status.as_u16(), 401 | 403 | 404 | 410) {
                    return Err(format!("HTTP ошибка аудио: {status}"));
                }
                match resp.error_for_status() {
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
                            last_err = format!("Ошибка чтения чанка {start}-{end}: {}", e.without_url());
                        }
                    },
                    Err(e) => {
                        last_err = format!("HTTP ошибка аудио: {}", e.without_url());
                    }
                }
            }
            Err(e) => {
                last_err = format!("Ошибка загрузки чанка {start}-{end}: {}", e.without_url());
            }
        }
    }
    Err(last_err)
}

pub async fn download_progressive_bytes(
    client: &Client,
    stream: &ResolvedRelayStream,
) -> Result<Vec<u8>, String> {
    let total = stream
        .content_length
        .or_else(|| crate::innertube::parse_clen_from_url(&stream.url));

    if is_googlevideo_url(&stream.url) {
        if let Some(total) = total.filter(|&n| n > 0 && n <= 128 * 1024 * 1024) {
            // Use sequential 1 MB ranged chunks over a single keep-alive connection.
            // Parallel TCP connections through rotating/dual-stack VPN proxies often land
            // on a different exit IP (`mip=...`) mid-track and trigger googlevideo 403s.
            const CHUNK_SIZE: u64 = 1024 * 1024;

            // Fetch chunk #2 (1 MiB+) first when total > 1 MiB to fail fast on YouTube's
            // offset-based 403 cap without downloading and discarding the first megabyte.
            let ranges = ordered_chunk_ranges(total, CHUNK_SIZE);
            let mut chunks: Vec<(u64, Vec<u8>)> = Vec::with_capacity(ranges.len());
            for (start, end) in ranges {
                let (_, chunk_bytes) = fetch_chunk_with_retry(
                    client.clone(),
                    stream.url.clone(),
                    stream.user_agent.clone(),
                    start,
                    end,
                )
                .await?;
                chunks.push((start, chunk_bytes));
            }
            chunks.sort_by_key(|(start, _)| *start);
            let chunk_count = chunks.len();
            let mut output = Vec::with_capacity(total as usize);
            for (_, chunk_bytes) in chunks {
                output.extend_from_slice(&chunk_bytes);
            }

            logger::log(
                "stream",
                format!("Downloaded googlevideo {total} bytes in {chunk_count} chunks"),
            );
            crate::innertube::mark_visitor_healthy();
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
        .map_err(|e| format!("Ошибка загрузки аудио: {}", e.without_url()))?
        .error_for_status()
        .map_err(|e| format!("HTTP ошибка аудио: {}", e.without_url()))?
        .bytes()
        .await
        .map_err(|e| format!("Ошибка чтения потока: {}", e.without_url()))?;
    Ok(bytes.to_vec())
}

pub async fn prefetch_progressive_bytes(
    client: &Client,
    stream: &ResolvedRelayStream,
    expected_duration_ms: u64,
) -> Result<Arc<Vec<u8>>, String> {
    check_duration(expected_duration_ms, stream.duration_ms)?;
    let bytes = Arc::new(download_progressive_bytes(client, stream).await?);
    let open_bytes = Arc::clone(&bytes);
    let decoded_duration = tokio::task::spawn_blocking(move || {
        SymphoniaSource::open(open_bytes, 0).map(|source| source.duration_ms())
    })
    .await
    .map_err(|e| format!("Ошибка потока декодирования: {e}"))??;
    check_duration(expected_duration_ms, decoded_duration)?;
    Ok(bytes)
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
    prepare_and_play_fade(
        client,
        engine,
        stream,
        epoch,
        effective_volume,
        fallback_duration_ms,
        need_loudness,
        0,
    )
    .await
}

pub type LiveBytesReceiver = tokio::sync::oneshot::Receiver<Arc<Vec<u8>>>;

// Keep the full safety margin unless the first bytes arrive at twice the media rate.
fn startup_bytes(total: u64, duration_ms: u64, received: usize, elapsed: Duration) -> usize {
    let ceiling = total.min(64 * 1024) as usize;
    if duration_ms == 0 || received < 32 * 1024 { return ceiling; }
    let bytes_per_second = total.saturating_mul(1000).div_ceil(duration_ms);
    if received as u128 * 1000 < 2 * bytes_per_second as u128 * elapsed.as_millis() {
        return ceiling;
    }
    ceiling.min(bytes_per_second.clamp(32 * 1024, 64 * 1024) as usize)
}

#[test]
fn startup_buffer_respects_rate_and_small_files() {
    let fast = Duration::from_millis(100);
    assert_eq!(startup_bytes(4096, 1000, 0, fast), 4096);
    assert_eq!(startup_bytes(3200000, 0, 32768, fast), 65536);
    assert_eq!(startup_bytes(3200000, 200000, 32768, fast), 32768);
    assert_eq!(startup_bytes(3200000, 200000, 32768, Duration::from_secs(2)), 65536);
    assert_eq!(startup_bytes(8000000, 200000, 32768, fast), 40000);
}
const PROGRESSIVE_CHUNK_SIZE: u64 = 1024 * 1024;

/// Spawns sequential keep-alive download for a `googlevideo` stream into a `ProgressiveBuffer`.
/// Signals `ready_rx` as soon as the initial buffer (or full file) arrives so playback can start
/// before the entire track finishes downloading, and signals `done_rx` when all bytes are cached.
async fn start_progressive_live_download(
    client: Client,
    engine: AudioEngine,
    stream: &ResolvedRelayStream,
    duration_ms: u64,
    total: u64,
) -> Result<(Arc<ProgressiveBuffer>, LiveBytesReceiver), String> {
    let buffer = ProgressiveBuffer::new(total);
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<Arc<Vec<u8>>>();

    let url = stream.url.clone();
    let user_agent = stream.user_agent.clone();
    let buf_task = Arc::clone(&buffer);
    let track_gen = engine.current_track_gen();
    let started = std::time::Instant::now();
    let mut ready_threshold = startup_bytes(total, duration_ms, 0, Duration::ZERO);

    tokio::spawn(async move {
        let mut ready_tx = Some(ready_tx);
        let mut start = 0u64;
        let mut chunk_idx = 0usize;

        while start < total {
            if engine.current_track_gen() != track_gen {
                buf_task.cancel();
                if let Some(tx) = ready_tx.take() {
                    let _ = tx.send(Err("Прервано переключением трека".to_string()));
                }
                return;
            }
            let end = (start + PROGRESSIVE_CHUNK_SIZE).min(total) - 1;
            let chunk_url = crate::innertube::url_with_range(&url, start, end);

            let mut resp_opt = None;
            let mut last_send_err = String::new();
            for attempt in 0..2 {
                if attempt > 0 {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
                if engine.current_track_gen() != track_gen {
                    buf_task.cancel();
                    if let Some(tx) = ready_tx.take() {
                        let _ = tx.send(Err("Прервано переключением трека".to_string()));
                    }
                    return;
                }
                let mut req = client.get(&chunk_url).timeout(Duration::from_secs(15));
                if let Some(ref ua) = user_agent {
                    req = req.header("User-Agent", ua.as_str());
                }
                match req.send().await {
                    Ok(r) => {
                        resp_opt = Some(r);
                        break;
                    }
                    Err(e) => {
                        last_send_err = format!("Ошибка загрузки чанка {start}-{end}: {}", e.without_url());
                        logger::log(
                            "stream",
                            format!(
                                "Live chunk send failed (attempt {}): {}",
                                attempt + 1, last_send_err
                            ),
                        );
                    }
                }
            }
            let mut resp = match resp_opt {
                Some(r) => r,
                None => {
                    buf_task.fail(last_send_err.clone());
                    if let Some(tx) = ready_tx.take() {
                        let _ = tx.send(Err(last_send_err));
                    }
                    return;
                }
            };

            let status = resp.status();
            if start == 0 || !status.is_success() {
                crate::innertube::log_route("googlevideo-live", &resp);
            }
            if !status.is_success() {
                let err = format!("HTTP ошибка аудио: {status}");
                if status.as_u16() == 403 && ready_tx.is_none() {
                    logger::log(
                        "stream",
                        format!("Live progressive hit HTTP 403 at offset {start}; invalidating visitorData"),
                    );
                    crate::innertube::invalidate_visitor_data();
                    crate::innertube::deprioritize_profile_for_url(&url);
                }
                buf_task.fail(err.clone());
                if let Some(tx) = ready_tx.take() {
                    let _ = tx.send(Err(err));
                }
                return;
            }

            let expected = (end - start + 1) as usize;
            let mut received = 0usize;
            loop {
                match resp.chunk().await {
                    Ok(Some(slice)) => {
                        if engine.current_track_gen() != track_gen {
                            buf_task.cancel();
                            if let Some(tx) = ready_tx.take() {
                                let _ = tx.send(Err("Прервано переключением трека".to_string()));
                            }
                            return;
                        }
                        buf_task.append(&slice);
                        received += slice.len();
                        if ready_tx.is_some() {
                            ready_threshold = startup_bytes(total, duration_ms, received, started.elapsed());
                        }
                        if ready_tx.is_some() && buf_task.loaded_len() >= ready_threshold {
                            if let Some(tx) = ready_tx.take() {
                                let _ = tx.send(Ok(()));
                            }
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        let err = format!("Ошибка чтения чанка {start}-{end}: {}", e.without_url());
                        buf_task.fail(err.clone());
                        if let Some(tx) = ready_tx.take() {
                            let _ = tx.send(Err(err));
                        }
                        return;
                    }
                }
            }

            if received != expected {
                let retry_start = start + received as u64;
                if retry_start <= end {
                    let tail = fetch_chunk_with_retry(
                        client.clone(),
                        url.clone(),
                        user_agent.clone(),
                        retry_start,
                        end,
                    )
                    .await;
                    match tail {
                        Ok((_, tail_bytes)) => {
                            buf_task.append(&tail_bytes);
                        }
                        Err(err) => {
                            buf_task.fail(err.clone());
                            if let Some(tx) = ready_tx.take() {
                                let _ = tx.send(Err(err));
                            }
                            return;
                        }
                    }
                }
            }

            if ready_tx.is_some() && buf_task.loaded_len() >= ready_threshold {
                if let Some(tx) = ready_tx.take() {
                    let _ = tx.send(Ok(()));
                }
            }

            chunk_idx += 1;
            start = end + 1;
        }

        buf_task.finish();
        crate::innertube::mark_visitor_healthy();
        if let Some(tx) = ready_tx.take() {
            let _ = tx.send(Ok(()));
        }
        logger::log(
            "stream",
            format!("Live progressive finished googlevideo {total} bytes in {chunk_idx} chunks"),
        );
        if let Some(full) = buf_task.complete_bytes() {
            let _ = done_tx.send(full);
        }
    });

    match ready_rx.await {
        Ok(Ok(())) => Ok((buffer, done_rx)),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("Прервана загрузка аудио".to_string()),
    }
}

pub async fn prepare_and_play_fade(
    client: Client,
    engine: AudioEngine,
    stream: ResolvedRelayStream,
    epoch: u64,
    effective_volume: f32,
    fallback_duration_ms: u64,
    need_loudness: bool,
    fade_in_ms: u16,
) -> Result<(ActiveStreamSource, u64, Option<f32>, Option<Arc<Vec<u8>>>), String> {
    let (src, dur, loudness, prog_bytes, _) = prepare_and_play_fade_stream(
        client,
        engine,
        stream,
        epoch,
        effective_volume,
        fallback_duration_ms,
        need_loudness,
        fade_in_ms,
    )
    .await?;
    Ok((src, dur, loudness, prog_bytes))
}

pub async fn prepare_and_play_fade_stream(
    client: Client,
    engine: AudioEngine,
    stream: ResolvedRelayStream,
    epoch: u64,
    effective_volume: f32,
    fallback_duration_ms: u64,
    need_loudness: bool,
    fade_in_ms: u16,
) -> Result<
    (
        ActiveStreamSource,
        u64,
        Option<f32>,
        Option<Arc<Vec<u8>>>,
        Option<LiveBytesReceiver>,
    ),
    String,
> {
    check_duration(fallback_duration_ms, stream.duration_ms)?;
    logger::log(
        "stream",
        format!(
            "Start stream epoch={epoch} is_hls={} source={} recording={}",
            stream.is_hls, stream.source, stream.recording_id.as_deref().unwrap_or("?")
        ),
    );
    if !stream.is_hls {
        let total_opt = stream
            .content_length
            .or_else(|| crate::innertube::parse_clen_from_url(&stream.url))
            .filter(|&n| n > 0 && n <= 128 * 1024 * 1024);

        // When the current visitorData session is already proven healthy, stream live starting
        // from an adaptive initial buffer instead of waiting for all 2-4 chunks to finish downloading.
        if is_googlevideo_url(&stream.url) && crate::innertube::is_visitor_healthy() {
            if let Some(total) = total_opt {
                let (buffer, done_rx) =
                    start_progressive_live_download(client.clone(), engine.clone(), &stream,
                        if stream.duration_ms > 0 { stream.duration_ms } else { fallback_duration_ms }, total)
                        .await?;
                if engine.current_epoch() != epoch {
                    buffer.cancel();
                    return Err("Прервано переключением трека".to_string());
                }
                let initial_bytes = buffer.loaded_len();
                let open_buf = Arc::clone(&buffer);
                let source_stream = tokio::task::spawn_blocking(move || {
                    SymphoniaSource::open_progressive(open_buf, 0)
                })
                .await
                .map_err(|e| format!("Ошибка потока декодирования: {e}"))??;
                if engine.current_epoch() != epoch {
                    buffer.cancel();
                    return Err("Прервано переключением трека".to_string());
                }
                let decoded_dur = source_stream.duration_ms();
                check_duration(fallback_duration_ms, decoded_dur)?;
                let dur = if decoded_dur > 0 {
                    decoded_dur
                } else {
                    fallback_duration_ms.max(stream.duration_ms)
                };
                engine
                    .start_with_decoded_fade(
                        epoch,
                        source_stream,
                        effective_volume,
                        0,
                        true,
                        true,
                        fade_in_ms,
                    )
                    .await?;
                let source = ActiveStreamSource::ProgressiveLive {
                    buffer,
                    duration_ms: dur,
                };
                logger::log(
                    "stream",
                    format!("Started live progressive playback at {initial_bytes}B (total={total}B)"),
                );
                return Ok((source, dur, None, None, Some(done_rx)));
            }
        }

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
            engine.clone(),
            &temp_source,
            epoch,
            0,
            effective_volume,
            need_loudness,
            true,
            fade_in_ms,
            fallback_duration_ms,
        )
        .await?;
        if engine.current_epoch() != epoch {
            return Err("Прервано переключением трека".to_string());
        }
        let dur = if decoded_dur > 0 {
            decoded_dur
        } else {
            fallback_duration_ms
        };
        let source = ActiveStreamSource::Progressive {
            bytes: Arc::clone(&bytes),
            duration_ms: dur,
        };
        return Ok((source, dur, measured, Some(bytes), None));
    }

    let mut playlist_opt = None;
    let mut last_hls_err = String::new();
    for attempt in 0..2 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        if engine.current_epoch() != epoch {
            return Err("Прервано переключением трека".to_string());
        }
        match client.get(&stream.url).send().await {
            Ok(resp) => {
                let status = resp.status();
                if matches!(status.as_u16(), 502..=504) && attempt == 0 {
                    last_hls_err = format!("HTTP ошибка HLS: {status}");
                    logger::log(
                        "stream",
                        format!("HLS playlist transient {status}; retrying once"),
                    );
                    continue;
                }
                match resp.error_for_status() {
                    Ok(ok_resp) => match ok_resp.text().await {
                        Ok(text) => {
                            playlist_opt = Some(text);
                            break;
                        }
                        Err(e) => {
                            last_hls_err = format!("Ошибка чтения HLS: {}", e.without_url());
                        }
                    },
                    Err(e) => {
                        return Err(format!("HTTP ошибка HLS: {}", e.without_url()));
                    }
                }
            }
            Err(e) => {
                last_hls_err = format!("Ошибка загрузки HLS: {}", e.without_url());
                if attempt == 0 {
                    logger::log("stream", format!("HLS playlist send failed ({last_hls_err}); retrying once"));
                }
            }
        }
    }
    let playlist = playlist_opt.ok_or(last_hls_err)?;

    let init_map_url = playlist.lines().find_map(|line| {
        let trimmed = line.trim();
        let rest = trimmed.strip_prefix("#EXT-X-MAP:")?;
        let uri_start = rest.find("URI=\"")? + 5;
        let uri_rest = &rest[uri_start..];
        let uri_end = uri_rest.find('"')?;
        Some(uri_rest[..uri_end].to_string())
    });

    let mut segments: Vec<HlsSegment> = Vec::new();
    let mut cur_ms: u64 = 0;
    let mut pending_dur_ms: Option<u64> = None;
    let mut has_segment_durations = true;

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
        let duration = pending_dur_ms.take();
        has_segment_durations &= duration.is_some();
        let seg_dur = duration.unwrap_or(10_000);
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
    if has_segment_durations {
        check_duration(fallback_duration_ms, cur_ms)?;
    }

    let init_bytes: Option<Arc<Vec<u8>>> = if let Some(map_url) = init_map_url {
        let bytes = client
            .get(&map_url)
            .send()
            .await
            .map_err(|e| format!("Ошибка загрузки init.mp4: {}", e.without_url()))?
            .error_for_status()
            .map_err(|e| format!("HTTP ошибка init.mp4: {}", e.without_url()))?
            .bytes()
            .await
            .map_err(|e| format!("Ошибка чтения init.mp4: {}", e.without_url()))?
            .to_vec();
        Some(Arc::new(bytes))
    } else {
        None
    };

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
        true,
        fade_in_ms,
        0,
    )
    .await?;
    let dur = source.duration_ms();
    Ok((source, dur, measured, None, None))
}

pub async fn play_from_source(
    client: Client,
    engine: AudioEngine,
    source: &ActiveStreamSource,
    epoch: u64,
    target_ms: u64,
    effective_volume: f32,
) -> Result<(), String> {
    play_from_source_with_autoplay(client, engine, source, epoch, target_ms, effective_volume, true)
        .await
}

pub async fn play_from_source_with_autoplay(
    client: Client,
    engine: AudioEngine,
    source: &ActiveStreamSource,
    epoch: u64,
    target_ms: u64,
    effective_volume: f32,
    auto_play: bool,
) -> Result<(), String> {
    let _ = play_from_source_inner(
        client,
        engine,
        source,
        epoch,
        target_ms,
        effective_volume,
        false,
        auto_play,
        0,
        0,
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
    auto_play: bool,
    fade_in_ms: u16,
    expected_duration_ms: u64,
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
            check_duration(expected_duration_ms, dur)?;
            // Start playback first; run BS.1770 loudness analysis after audio begins.
            engine
                .start_with_decoded_fade(
                    epoch,
                    source_stream,
                    effective_volume,
                    target_ms,
                    true,
                    auto_play,
                    fade_in_ms,
                )
                .await?;
            let measured = if need_loudness && target_ms == 0 && engine.current_epoch() == epoch {
                let loud_bytes = Arc::clone(bytes);
                tokio::task::spawn_blocking(move || measure_bytes_loudness_db(loud_bytes))
                    .await
                    .ok()
                    .flatten()
            } else {
                None
            };
            Ok((measured, dur))
        }
        ActiveStreamSource::ProgressiveLive { buffer, .. } => {
            if engine.current_epoch() != epoch {
                return Ok((None, 0));
            }
            let open_buf = Arc::clone(buffer);
            let source_stream = tokio::task::spawn_blocking(move || {
                SymphoniaSource::open_progressive(open_buf, target_ms)
            })
            .await
            .map_err(|e| format!("Ошибка потока декодирования: {e}"))??;
            if engine.current_epoch() != epoch {
                return Ok((None, 0));
            }
            let dur = source_stream.duration_ms();
            check_duration(expected_duration_ms, dur)?;
            engine
                .start_with_decoded_fade(
                    epoch,
                    source_stream,
                    effective_volume,
                    target_ms,
                    true,
                    auto_play,
                    fade_in_ms,
                )
                .await?;
            Ok((None, dur))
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
                .map_err(|e| format!("Ошибка сегмента {start_idx}: {}", e.without_url()))?
                .error_for_status()
                .map_err(|e| format!("HTTP ошибка сегмента {start_idx}: {}", e.without_url()))?
                .bytes()
                .await
                .map_err(|e| format!("Ошибка чтения сегмента {start_idx}: {}", e.without_url()))?;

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
            let all_loaded = start_idx + 1 >= segments.len();
            // Start first HLS segment immediately before running loudness analysis.
            engine
                .start_with_decoded_fade(
                    epoch,
                    source_stream,
                    effective_volume,
                    target_ms,
                    all_loaded,
                    auto_play,
                    fade_in_ms,
                )
                .await?;
            let measured = if need_loudness && target_ms == 0 && engine.current_epoch() == epoch {
                let loud_arc = Arc::clone(&first_arc);
                tokio::task::spawn_blocking(move || measure_bytes_loudness_db(loud_arc))
                    .await
                    .ok()
                    .flatten()
            } else {
                None
            };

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
    fn ordered_chunk_ranges_fetches_chunk_two_first() {
        assert_eq!(ordered_chunk_ranges(500_000, 1_048_576), vec![(0, 499_999)]);
        assert_eq!(
            ordered_chunk_ranges(1_867_033, 1_048_576),
            vec![(1_048_576, 1_867_032), (0, 1_048_575)]
        );
        assert_eq!(
            ordered_chunk_ranges(3_530_466, 1_048_576),
            vec![
                (1_048_576, 2_097_151),
                (0, 1_048_575),
                (2_097_152, 3_145_727),
                (3_145_728, 3_530_465),
            ]
        );
    }
}
