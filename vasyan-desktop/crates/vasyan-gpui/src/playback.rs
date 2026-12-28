use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::task::AbortHandle;
use vasyan_core::api::VasyanApi;
use vasyan_core::audio::{
    cached_track_level, effective_audio_volume, normalization_gain, play_cached_bytes_fade,
    prefetch_progressive_bytes, prepare_and_play_fade_stream, ActiveStreamSource, AudioEngine,
};
use vasyan_core::logger;
use vasyan_core::models::{ResolvedRelayStream, Track};
use vasyan_core::recording::DURATION_MISMATCH;
use vasyan_core::storage;
use vasyan_core::stream_resolver::{
    resolve_alternate_youtube_recording_with_probe, resolve_youtube_recording_with_probe,
};

pub struct PlayTrackOutcome {
    pub epoch: u64,
    pub track_id: String,
    pub source_label: String,
    pub norm_gain: f32,
    pub duration_ms: u64,
    pub active_stream: Option<ActiveStreamSource>,
    pub measured_loudness: Option<f32>,
    pub startup_ms: u64,
    pub startup_path: &'static str,
    pub resolve_ms: u64,
    pub result: Result<(), String>,
}

fn stream_label(source: &str) -> String {
    match source {
        "soundcloud" => "SC",
        "yandex" => "ЯМ",
        _ => "YT",
    }.to_owned()
}

static PREFETCH_GEN: AtomicU64 = AtomicU64::new(0);
static PREFETCH_HANDLES: OnceLock<Mutex<Vec<AbortHandle>>> = OnceLock::new();
static HOVER_RESOLVE_GEN: AtomicU64 = AtomicU64::new(0);
static HOVER_RESOLVE_TRACK: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static PRE_RESOLVE_INFLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

pub fn cancel_hover_pre_resolve(track_id: &str) {
    let lock = HOVER_RESOLVE_TRACK.get_or_init(|| Mutex::new(None));
    let matches_active = lock
        .lock()
        .map(|mut cur| {
            if cur.as_deref() == Some(track_id) {
                *cur = None;
                true
            } else {
                false
            }
        })
        .unwrap_or(false);
    if matches_active {
        HOVER_RESOLVE_GEN.fetch_add(1, Ordering::Relaxed);
    }
}

/// Immediately pre-resolves a track's stream URL (no probe) so clicking finishes faster.
pub fn pre_resolve_track(api: VasyanApi, track: Track, preferred_platform: String) {
    if track.id.is_empty() || shared_stream_resolver().get_cached(&track.id).is_some() {
        return;
    }
    let track_id = track.id.clone();
    crate::runtime::tokio_runtime().spawn(async move {
        let already_cached = tokio::task::spawn_blocking({
            let id = track_id.clone();
            move || {
                    if !storage::has_cached_audio(&id) { return false; }
                    if let Some(bytes) = storage::load_cached_audio(&id) {
                        cached_track_level(&bytes, true);
                    }
                    true
                }
        })
        .await
        .unwrap_or(false);
        if already_cached {
            return;
        }
        let inflight = PRE_RESOLVE_INFLIGHT.get_or_init(|| Mutex::new(HashSet::new()));
        let acquired = inflight
            .lock()
            .map(|mut s| s.insert(track_id.clone()))
            .unwrap_or(false);
        if !acquired {
            return;
        }
        let _guard = InflightGuard {
            lock: inflight,
            track_id: track_id.clone(),
        };
        let t0 = Instant::now();
        let priority =
            vasyan_core::stream_resolver::PlatformPriority::from_str_opt(true, &preferred_platform);
        if shared_stream_resolver()
            .resolve(&api, &track, priority, false)
            .await
            .is_ok()
        {
            logger::log(
                "perf",
                format!("Pre-resolved {track_id} in {}ms", t0.elapsed().as_millis()),
            );
        }
    });
}

/// Debounced hover pre-resolve: waits 150 ms so sweeping across rows does not spam requests.
pub fn schedule_hover_pre_resolve(api: VasyanApi, track: Track, preferred_platform: String) {
    let hover_gen = HOVER_RESOLVE_GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let lock = HOVER_RESOLVE_TRACK.get_or_init(|| Mutex::new(None));
    if let Ok(mut cur) = lock.lock() {
        *cur = Some(track.id.clone());
    }
    if track.id.is_empty() || shared_stream_resolver().get_cached(&track.id).is_some() {
        return;
    }
    crate::runtime::tokio_runtime().spawn(async move {
        tokio::time::sleep(Duration::from_millis(150)).await;
        if HOVER_RESOLVE_GEN.load(Ordering::Relaxed) != hover_gen {
            return;
        }
        pre_resolve_track(api, track, preferred_platform);
    });
}

/// Ensures `track_id` is always removed from the in-flight set, even when the task is aborted.
struct InflightGuard<'a> {
    lock: &'a Mutex<HashSet<String>>,
    track_id: String,
}

impl Drop for InflightGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut set) = self.lock.lock() {
            set.remove(&self.track_id);
        }
    }
}

async fn analyze_recording(
    api: VasyanApi,
    track_id: String,
    bytes: Arc<Vec<u8>>,
    correction: tokio::sync::oneshot::Sender<(f32, f32)>,
    previous: Option<f32>,
) {
    let measured = tokio::task::spawn_blocking(move || cached_track_level(&bytes, true)).await;
    if let Ok(Some(level)) = measured {
        let _ = correction.send((level.db, level.gain()));
        if previous.is_none_or(|db| (db - level.db).abs() > 0.1) {
            api.report_track_loudness(&track_id, level.db).await;
        }
    }
}

pub fn cancel_prefetches() {
    PREFETCH_GEN.fetch_add(1, Ordering::SeqCst);
    let handles = PREFETCH_HANDLES.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut guard) = handles.lock() {
        for h in guard.drain(..) {
            h.abort();
        }
    }
}

pub fn clear_streams() {
    cancel_prefetches();
    shared_stream_resolver().clear_cache();
}

/// Cache the next track and independently resolve only the URL of its successor.
pub fn schedule_prefetch_upcoming(
    api: VasyanApi,
    tracks: Vec<Track>,
    preferred_platform: String,
    cache_max_mb: u64,
) {
    cancel_prefetches();
    let generation = PREFETCH_GEN.load(Ordering::SeqCst);
    let mut seen = HashSet::new();
    let batch = tracks.into_iter()
        .filter(|t| !t.id.is_empty() && seen.insert(t.id.clone()))
        .take(2);
    for (slot, track) in batch.enumerate() {
        let api = api.clone();
        let preferred = preferred_platform.clone();
        let handle = crate::runtime::tokio_runtime().spawn(async move {
            if slot == 1 {
                tokio::time::sleep(Duration::from_millis(750)).await;
            }
            let id = track.id.clone();
            let cached = tokio::task::spawn_blocking(move || {
                if !storage::has_cached_audio(&id) { return false; }
                if slot == 1 { return true; }
                if let Some(bytes) = storage::load_cached_audio(&id) {
                    cached_track_level(&bytes, true);
                    return true;
                }
                false
            }).await.unwrap_or(false);
            if cached || PREFETCH_GEN.load(Ordering::SeqCst) != generation {
                return;
            }
            let start = Instant::now();
            let Ok(stream) = resolve_with_priority(&api, &track, &preferred).await else { return };
            if slot == 1 || stream.is_hls || PREFETCH_GEN.load(Ordering::SeqCst) != generation {
                return;
            }
            if let Ok(bytes) = prefetch_progressive_bytes(api.http(), &stream, track.duration_ms).await {
                tokio::task::spawn_blocking(move || {
                    if PREFETCH_GEN.load(Ordering::SeqCst) != generation { return; }
                    storage::save_cached_audio(&track.id, &bytes, cache_max_mb);
                    cached_track_level(&bytes, true);
                    logger::log("perf", format!("Prefetched {} in {}ms", track.id, start.elapsed().as_millis()));
                });
            }
        });
        if let Ok(mut handles) = PREFETCH_HANDLES.get_or_init(|| Mutex::new(Vec::new())).lock() {
            handles.push(handle.abort_handle());
        }
    }
}

pub async fn resolve_and_play_track(
    api: VasyanApi,
    engine: AudioEngine,
    track: Track,
    epoch: u64,
    user_vol: f32,
    preferred_platform: String,
    cache_max_mb: u64,
    known_loudness: Option<f32>,
    fade_in_ms: u16,
    correction: tokio::sync::oneshot::Sender<(f32, f32)>,
) -> PlayTrackOutcome {
    let t_total = Instant::now();
    let track_id = track.id.clone();
    let track_dur = track.duration_ms;

    let t_cache = Instant::now();
    let cached_opt = tokio::task::spawn_blocking({
        let id = track_id.clone();
        move || {
            let bytes = storage::load_cached_audio(&id)?;
            let level = cached_track_level(&bytes, true);
            Some((bytes, level))
        }
    })
    .await
    .ok()
    .flatten();
    let cache_ms = t_cache.elapsed().as_millis() as u64;

    if let Some((cached_bytes, level)) = cached_opt {
        let norm_gain = level.map(|m| m.gain()).unwrap_or_else(|| normalization_gain(known_loudness));
        let effective_vol = effective_audio_volume(user_vol, norm_gain);
        let t_play = Instant::now();
        match play_cached_bytes_fade(
            engine.clone(),
            cached_bytes,
            epoch,
            effective_vol,
            track_dur,
            false,
            fade_in_ms,
        )
        .await
        {
            Ok((src, resolved_dur, _)) => {
                let play_ms = t_play.elapsed().as_millis() as u64;
                let total_ms = t_total.elapsed().as_millis() as u64;
                logger::log(
                    "perf",
                    format!(
                        "Play {track_id} via CACHE: cache={cache_ms}ms play={play_ms}ms total={total_ms}ms"
                    ),
                );
                if let Some(m) = level.filter(|m| known_loudness.is_none_or(|db| (db - m.db).abs() > 0.1)) {
                    let report_id = track_id.clone();
                    tokio::spawn(async move { api.report_track_loudness(&report_id, m.db).await; });
                }
                return PlayTrackOutcome {
                    epoch,
                    track_id,
                    source_label: "CACHE".to_string(),
                    norm_gain,
                    duration_ms: resolved_dur,
                    active_stream: Some(src),
                    measured_loudness: level.map(|m| m.db),
                    startup_path: "local",
                    resolve_ms: 0,
                    startup_ms: total_ms,
                    result: Ok(()),
                };
            }
            Err(e) => {
                logger::log("cache", format!("Cached decode failed ({track_id}): {e}"));
            }
        }
    }

    let t_resolve = Instant::now();
    let had_cached_url = shared_stream_resolver().get_cached(&track.id).is_some();
    let startup_path = if had_cached_url { "preparedURL" } else { "network" };
    let resolved = match resolve_with_priority(&api, &track, &preferred_platform).await {
        Ok(s) => s,
        Err(e) => {
            if vasyan_core::yt_dlp::is_available() && engine.current_epoch() == epoch {
                logger::log(
                    "player",
                    format!("Primary resolve failed for {} ({e}), trying yt-dlp", track.id),
                );
                match vasyan_core::yt_dlp::resolve_youtube_track(&track).await {
                    Ok(s) => {
                        shared_stream_resolver().put_cached(
                            &track.id,
                            s.clone(),
                            Duration::from_secs(12 * 60),
                        );
                        s
                    }
                    Err(yt_err) => {
                        logger::log(
                            "player",
                            format!("yt-dlp fallback failed for {}: {yt_err}", track.id),
                        );
                        return PlayTrackOutcome {
                            epoch,
                            track_id,
                            source_label: String::new(),
                            norm_gain: 0.90,
                            duration_ms: track_dur,
                            active_stream: None,
                            measured_loudness: None,
                            startup_path,
                            resolve_ms: t_resolve.elapsed().as_millis() as u64,
                            startup_ms: t_total.elapsed().as_millis() as u64,
                            result: Err(e),
                        };
                    }
                }
            } else {
                return PlayTrackOutcome {
                    epoch,
                    track_id,
                    source_label: String::new(),
                    norm_gain: 0.90,
                    duration_ms: track_dur,
                    active_stream: None,
                    measured_loudness: None,
                    startup_path,
                    resolve_ms: t_resolve.elapsed().as_millis() as u64,
                    startup_ms: t_total.elapsed().as_millis() as u64,
                    result: Err(e),
                };
            }
        }
    };
    let resolve_ms = t_resolve.elapsed().as_millis() as u64;

    let mut current_stream = resolved;
    let mut retried_yt = current_stream.source == "yt-dlp";
    let mut retried_relay = false;
    let mut retried_yt_dlp = current_stream.source == "yt-dlp";

    loop {
        let source_label = stream_label(&current_stream.source);
        let initial_loudness = current_stream.loudness_db.or(known_loudness);
        let norm_gain = normalization_gain(initial_loudness);
        let effective_vol = effective_audio_volume(user_vol, norm_gain);
        let resolved_loudness = current_stream.loudness_db;
        let stream_source = current_stream.source.clone();
        let recording_id = current_stream.recording_id.clone();

        let t_play = Instant::now();
        match prepare_and_play_fade_stream(
            api.http().clone(),
            engine.clone(),
            current_stream,
            epoch,
            effective_vol,
            track_dur,
            false,
            fade_in_ms,
        )
        .await
        {
            Ok((src, resolved_dur, _, prog_bytes, live_done_rx)) => {
                let play_ms = t_play.elapsed().as_millis() as u64;
                let total_ms = t_total.elapsed().as_millis() as u64;
                logger::log(
                    "perf",
                    format!(
                        "Play {track_id} via {source_label} (url_cache={had_cached_url} live={}): cache={cache_ms}ms resolve={resolve_ms}ms play={play_ms}ms total={total_ms}ms",
                        live_done_rx.is_some()
                    ),
                );
                if let Some(bytes) = prog_bytes {
                    let save_id = track_id.clone();
                    tokio::task::spawn_blocking(move || {
                        storage::save_cached_audio(&save_id, &bytes, cache_max_mb);
                    });
                }
                let save_id = track_id.clone();
                if let Some(done_rx) = live_done_rx {
                    tokio::spawn(async move {
                        if let Ok(full_bytes) = done_rx.await {
                            let cache_bytes = Arc::clone(&full_bytes);
                            let cid = save_id.clone();
                            tokio::task::spawn_blocking(move || {
                                storage::save_cached_audio(&cid, &cache_bytes, cache_max_mb);
                            });
                            analyze_recording(api, save_id, full_bytes, correction, known_loudness).await;
                        }
                    });
                } else if let ActiveStreamSource::Progressive { bytes, .. } = &src {
                    tokio::spawn(analyze_recording(api, save_id, bytes.clone(), correction, known_loudness));
                }
                return PlayTrackOutcome {
                    epoch,
                    track_id,
                    source_label,
                    norm_gain,
                    duration_ms: resolved_dur,
                    active_stream: Some(src),
                    measured_loudness: resolved_loudness,
                    startup_path,
                    resolve_ms,
                    startup_ms: total_ms,
                    result: Ok(()),
                };
            }
            Err(e) => {
                if engine.current_epoch() == epoch {
                    shared_stream_resolver().invalidate(&track.id);
                    if !retried_yt {
                        retried_yt = true;
                        logger::log(
                            "player",
                            format!("Stream {stream_source} failed ({e}), checking YouTube"),
                        );
                        let fresh = tokio::time::timeout(Duration::from_secs(8), async {
                            if stream_source == "soundcloud" {
                                retried_relay = true;
                                resolve_youtube_recording_with_probe(&api, &track, true, false).await
                            } else if stream_source == "yandex" {
                                resolve_youtube_recording_with_probe(&api, &track, true, false).await
                            } else if let Some(rejected_id) =
                                recording_id.as_deref().filter(|_| e.starts_with(DURATION_MISMATCH))
                            {
                                resolve_alternate_youtube_recording_with_probe(
                                    &api,
                                    &track,
                                    true,
                                    false,
                                    rejected_id,
                                )
                                .await
                            } else if stream_source == "youtube" && e.contains("403") {
                                vasyan_core::innertube::invalidate_visitor_data();
                                vasyan_core::innertube::deprioritize_preferred_profile();
                                resolve_youtube_recording_with_probe(&api, &track, true, false).await
                            } else {
                                resolve_with_priority(&api, &track, &preferred_platform).await
                            }
                        }).await;
                        if let Ok(Ok(fresh)) = fresh {
                            if fresh.source == "soundcloud" { retried_relay = true; }
                            if fresh.source == "yt-dlp" { retried_yt_dlp = true; }
                            current_stream = fresh;
                            continue;
                        }
                    }
                    if stream_source == "youtube" && e.contains("403") {
                        shared_stream_resolver().mark_prefer_relay();
                    }
                    let prefer_youtube = preferred_platform.eq_ignore_ascii_case("youtube");
                    if prefer_youtube
                        && !retried_yt_dlp
                        && stream_source == "youtube"
                        && vasyan_core::yt_dlp::is_available()
                    {
                        retried_yt_dlp = true;
                        logger::log(
                            "player",
                            format!("{stream_source} stream failed ({e}), trying yt-dlp"),
                        );
                        match vasyan_core::yt_dlp::resolve_youtube_track(&track).await {
                            Ok(yt_stream) => {
                                shared_stream_resolver().put_cached(
                                    &track.id,
                                    yt_stream.clone(),
                                    Duration::from_secs(12 * 60),
                                );
                                current_stream = yt_stream;
                                continue;
                            }
                            Err(yt_err) => {
                                logger::log(
                                    "player",
                                    format!("yt-dlp fallback failed for {}: {yt_err}", track.id),
                                );
                            }
                        }
                    }
                    if !retried_relay && stream_source != "soundcloud" {
                        retried_relay = true;
                        logger::log(
                            "player",
                            format!("{stream_source} stream failed ({e}), falling back to relay"),
                        );
                        match tokio::time::timeout(Duration::from_secs(8), api.resolve_stream(&track)).await {
                            Ok(Ok(relay_stream)) => {
                                current_stream = relay_stream;
                                continue;
                            }
                            Ok(Err(relay_err)) => {
                                logger::log(
                                    "player",
                                    format!("SoundCloud relay failed for {}: {relay_err}", track.id),
                                );
                            }
                            Err(_) => {
                                logger::log(
                                    "player",
                                    format!("SoundCloud relay timed out for {}", track.id),
                                );
                            }
                        }
                    }
                    if !retried_yt_dlp && vasyan_core::yt_dlp::is_available() {
                        retried_yt_dlp = true;
                        logger::log(
                            "player",
                            format!("Trying yt-dlp fallback for {} after {stream_source} ({e})", track.id),
                        );
                        match vasyan_core::yt_dlp::resolve_youtube_track(&track).await {
                            Ok(yt_stream) => {
                                shared_stream_resolver().put_cached(
                                    &track.id,
                                    yt_stream.clone(),
                                    Duration::from_secs(12 * 60),
                                );
                                current_stream = yt_stream;
                                continue;
                            }
                            Err(yt_err) => {
                                logger::log(
                                    "player",
                                    format!("yt-dlp fallback failed for {}: {yt_err}", track.id),
                                );
                            }
                        }
                    }

                }
                return PlayTrackOutcome {
                    epoch,
                    track_id,
                    source_label,
                    norm_gain,
                    duration_ms: track_dur,
                    active_stream: None,
                    measured_loudness: None,
                    startup_path,
                    resolve_ms,
                    startup_ms: t_total.elapsed().as_millis() as u64,
                    result: Err(e),
                };
            }
        }
    }
}

pub fn has_prepared_stream(id: &str) -> bool {
    shared_stream_resolver().get_cached(id).is_some()
}

fn shared_stream_resolver() -> &'static vasyan_core::stream_resolver::StreamResolver {
    static RESOLVER: OnceLock<vasyan_core::stream_resolver::StreamResolver> = OnceLock::new();
    RESOLVER.get_or_init(vasyan_core::stream_resolver::StreamResolver::new)
}

pub async fn recover_and_seek(
    api: VasyanApi,
    engine: AudioEngine,
    track: Track,
    epoch: u64,
    target_ms: u64,
    effective_vol: f32,
    auto_play: bool,
    preferred_platform: String,
    cache_max_mb: u64,
) -> Result<(ActiveStreamSource, String), String> {
    shared_stream_resolver().invalidate(&track.id);
    let stream = match resolve_youtube_recording_with_probe(&api, &track, true, false).await {
        Ok(s) => s,
        Err(_) => match resolve_with_priority(&api, &track, &preferred_platform).await {
            Ok(s) => s,
            Err(primary_err) => {
                if vasyan_core::yt_dlp::is_available() {
                    logger::log(
                        "player",
                        format!("Seek recovery primary resolve failed for {} ({primary_err}), trying yt-dlp", track.id),
                    );
                    let yt = vasyan_core::yt_dlp::resolve_youtube_track(&track).await?;
                    shared_stream_resolver().put_cached(
                        &track.id,
                        yt.clone(),
                        Duration::from_secs(12 * 60),
                    );
                    yt
                } else {
                    return Err(primary_err);
                }
            }
        },
    };
    if engine.current_epoch() != epoch {
        return Err("Прервано переключением трека".to_string());
    }
    let source_label = stream_label(&stream.source);
    if stream.is_hls {
        let (src, _, _, _) = prepare_and_play_fade_stream(
            api.http().clone(),
            engine.clone(),
            stream,
            epoch,
            effective_vol,
            track.duration_ms,
            false,
            0,
        )
        .await
        .map(|(s, d, l, b, _)| (s, d, l, b))?;
        vasyan_core::audio::play_from_source_with_autoplay(
            api.http().clone(),
            engine,
            &src,
            epoch,
            target_ms,
            effective_vol,
            auto_play,
        )
        .await?;
        return Ok((src, source_label));
    }
    let bytes = Arc::new(
        vasyan_core::audio::download_bytes_for_recovery(api.http(), &stream).await?,
    );
    if engine.current_epoch() != epoch {
        return Err("Прервано переключением трека".to_string());
    }
    let src = ActiveStreamSource::Progressive {
        bytes: Arc::clone(&bytes),
        duration_ms: stream.duration_ms.max(track.duration_ms),
    };
    vasyan_core::audio::play_from_source_with_autoplay(
        api.http().clone(),
        engine,
        &src,
        epoch,
        target_ms,
        effective_vol,
        auto_play,
    )
    .await?;
    let save_id = track.id.clone();
    tokio::task::spawn_blocking(move || {
        storage::save_cached_audio(&save_id, &bytes, cache_max_mb);
    });
    Ok((src, source_label))
}

async fn resolve_with_priority(
    api: &VasyanApi,
    track: &Track,
    preferred_platform: &str,
) -> Result<ResolvedRelayStream, String> {
    use vasyan_core::stream_resolver::PlatformPriority;

    let resolver = shared_stream_resolver();
    let priority = PlatformPriority::from_str_opt(true, preferred_platform);
    tokio::time::timeout(Duration::from_secs(12), resolver.resolve_for_playback(api, track, priority))
        .await
        .map_err(|_| "Истекло время поиска аудио".to_string())?
}
