use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::task::AbortHandle;
use vasyan_core::api::LinerApi;
use vasyan_core::audio::{
    effective_audio_volume, measure_bytes_loudness_db, normalization_gain, play_cached_bytes_fade,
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
    pub result: Result<(), String>,
}

static PREFETCH_GEN: AtomicU64 = AtomicU64::new(0);
static PREFETCH_HANDLES: OnceLock<Mutex<Vec<AbortHandle>>> = OnceLock::new();
static PREFETCH_INFLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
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
pub fn pre_resolve_track(api: LinerApi, track: Track, preferred_platform: String) {
    if track.id.is_empty() || shared_stream_resolver().get_cached(&track.id).is_some() {
        return;
    }
    let track_id = track.id.clone();
    crate::runtime::tokio_runtime().spawn(async move {
        let already_cached = tokio::task::spawn_blocking({
            let id = track_id.clone();
            move || storage::has_cached_audio(&id)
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
pub fn schedule_hover_pre_resolve(api: LinerApi, track: Track, preferred_platform: String) {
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

/// Ensures `track_id` is always removed from `PREFETCH_INFLIGHT`, even when the task is aborted.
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

fn spawn_background_loudness_report(
    api: LinerApi,
    track_id: String,
    source: &ActiveStreamSource,
) {
    let ActiveStreamSource::Progressive { bytes, .. } = source else {
        return;
    };
    let loud_bytes = Arc::clone(bytes);
    tokio::spawn(async move {
        let measured = tokio::task::spawn_blocking(move || measure_bytes_loudness_db(loud_bytes))
            .await
            .ok()
            .flatten();
        if let Some(db) = measured {
            let mut map = storage::load_loudness_map();
            map.insert(track_id.clone(), db);
            let _ = tokio::task::spawn_blocking(move || {
                storage::save_loudness_map(&map);
            })
            .await;
            api.report_track_loudness(&track_id, db).await;
        }
    });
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

/// Prefetches up to 3 upcoming tracks sequentially on the Tokio runtime.
/// Cancels any previous stale prefetch batch and skips already cached/in-flight tracks.
pub fn schedule_prefetch_upcoming(
    api: LinerApi,
    tracks: Vec<Track>,
    preferred_platform: String,
    cache_max_mb: u64,
) {
    cancel_prefetches();
    let prefetch_gen = PREFETCH_GEN.load(Ordering::SeqCst);

    let mut seen = HashSet::new();
    let batch: Vec<Track> = tracks
        .into_iter()
        .filter(|t| !t.id.is_empty() && seen.insert(t.id.clone()))
        .take(3)
        .collect();
    if batch.is_empty() {
        return;
    }

    let handle = crate::runtime::tokio_runtime().spawn(async move {
        let inflight_lock = PREFETCH_INFLIGHT.get_or_init(|| Mutex::new(HashSet::new()));
        for track in batch {
            if PREFETCH_GEN.load(Ordering::SeqCst) != prefetch_gen {
                return;
            }
            let track_id = track.id.clone();
            let already_cached = tokio::task::spawn_blocking({
                let id = track_id.clone();
                move || storage::has_cached_audio(&id)
            })
            .await
            .unwrap_or(false);
            if already_cached {
                continue;
            }
            let acquired = inflight_lock
                .lock()
                .map(|mut s| s.insert(track_id.clone()))
                .unwrap_or(false);
            if !acquired {
                continue;
            }
            let _guard = InflightGuard {
                lock: inflight_lock,
                track_id: track_id.clone(),
            };

            let t0 = Instant::now();
            let res = resolve_with_priority(&api, &track, &preferred_platform).await;
            if PREFETCH_GEN.load(Ordering::SeqCst) != prefetch_gen {
                return;
            }
            if let Ok(stream) = res {
                if !stream.is_hls {
                    if let Ok(bytes) =
                        prefetch_progressive_bytes(api.http(), &stream, track.duration_ms).await
                    {
                        if PREFETCH_GEN.load(Ordering::SeqCst) == prefetch_gen {
                            let save_id = track_id.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                storage::save_cached_audio(&save_id, &bytes, cache_max_mb);
                            })
                            .await;
                            logger::log(
                                "perf",
                                format!(
                                    "Prefetched {track_id} ({}) to cache in {}ms",
                                    stream.source,
                                    t0.elapsed().as_millis()
                                ),
                            );
                        }
                    }
                } else {
                    logger::log(
                        "perf",
                        format!(
                            "Pre-resolved HLS {track_id} ({}) in {}ms",
                            stream.source,
                            t0.elapsed().as_millis()
                        ),
                    );
                }
            }
            drop(_guard);
        }
    });

    let handles = PREFETCH_HANDLES.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut guard) = handles.lock() {
        guard.push(handle.abort_handle());
    }
}

pub async fn resolve_and_play_track(
    api: LinerApi,
    engine: AudioEngine,
    track: Track,
    epoch: u64,
    user_vol: f32,
    preferred_platform: String,
    cache_max_mb: u64,
    known_loudness: Option<f32>,
    fade_in_ms: u16,
) -> PlayTrackOutcome {
    let t_total = Instant::now();
    let track_id = track.id.clone();
    let track_dur = track.duration_ms;

    let t_cache = Instant::now();
    let cached_opt = tokio::task::spawn_blocking({
        let id = track_id.clone();
        move || storage::load_cached_audio(&id)
    })
    .await
    .ok()
    .flatten();
    let cache_ms = t_cache.elapsed().as_millis() as u64;

    if let Some(cached_bytes) = cached_opt {
        let norm_gain = normalization_gain(known_loudness);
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
                if known_loudness.is_none() {
                    spawn_background_loudness_report(api.clone(), track_id.clone(), &src);
                }
                return PlayTrackOutcome {
                    epoch,
                    track_id,
                    source_label: "CACHE".to_string(),
                    norm_gain,
                    duration_ms: resolved_dur,
                    active_stream: Some(src),
                    measured_loudness: None,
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
    let resolved = match resolve_with_priority(&api, &track, &preferred_platform).await {
        Ok(s) => s,
        Err(e) => {
            return PlayTrackOutcome {
                epoch,
                track_id,
                source_label: String::new(),
                norm_gain: 0.90,
                duration_ms: track_dur,
                active_stream: None,
                measured_loudness: None,
                startup_ms: t_total.elapsed().as_millis() as u64,
                result: Err(e),
            };
        }
    };
    let resolve_ms = t_resolve.elapsed().as_millis() as u64;

    let mut current_stream = resolved;
    let mut retried_yt = false;
    let mut retried_relay = false;

    loop {
        let source_label = if current_stream.source == "soundcloud" {
            "SC".to_string()
        } else {
            "YT".to_string()
        };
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
                let store_db = if let Some(done_rx) = live_done_rx {
                    let save_id = track_id.clone();
                    let api_clone = api.clone();
                    let need_bg_loudness = initial_loudness.is_none();
                    tokio::spawn(async move {
                        if let Ok(full_bytes) = done_rx.await {
                            let cache_bytes = Arc::clone(&full_bytes);
                            let cid = save_id.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                storage::save_cached_audio(&cid, &cache_bytes, cache_max_mb);
                            })
                            .await;
                            if need_bg_loudness {
                                let measured = tokio::task::spawn_blocking(move || {
                                    measure_bytes_loudness_db(full_bytes)
                                })
                                .await
                                .ok()
                                .flatten();
                                if let Some(db) = measured {
                                    let mut map = storage::load_loudness_map();
                                    map.insert(save_id.clone(), db);
                                    let _ = tokio::task::spawn_blocking(move || {
                                        storage::save_loudness_map(&map);
                                    })
                                    .await;
                                    api_clone.report_track_loudness(&save_id, db).await;
                                }
                            }
                        }
                    });
                    resolved_loudness
                } else if initial_loudness.is_some() {
                    resolved_loudness
                } else {
                    spawn_background_loudness_report(api.clone(), track_id.clone(), &src);
                    None
                };
                return PlayTrackOutcome {
                    epoch,
                    track_id,
                    source_label,
                    norm_gain,
                    duration_ms: resolved_dur,
                    active_stream: Some(src),
                    measured_loudness: store_db,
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
                        let fresh = if stream_source == "soundcloud" {
                            retried_relay = true;
                            tokio::time::timeout(
                                Duration::from_secs(10),
                                resolve_youtube_recording_with_probe(&api, &track, true, false),
                            )
                            .await
                            .unwrap_or_else(|_| Err("Истекло время проверки YouTube".to_string()))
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
                        };
                        if let Ok(fresh) = fresh {
                            current_stream = fresh;
                            continue;
                        }
                    }
                    if !retried_relay && stream_source == "youtube" {
                        retried_relay = true;
                        logger::log(
                            "player",
                            format!("YouTube stream failed ({e}), falling back to relay"),
                        );
                        if let Ok(relay_stream) = api.resolve_stream(&track).await {
                            current_stream = relay_stream;
                            continue;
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
                    startup_ms: t_total.elapsed().as_millis() as u64,
                    result: Err(e),
                };
            }
        }
    }
}

fn shared_stream_resolver() -> &'static vasyan_core::stream_resolver::StreamResolver {
    static RESOLVER: OnceLock<vasyan_core::stream_resolver::StreamResolver> = OnceLock::new();
    RESOLVER.get_or_init(vasyan_core::stream_resolver::StreamResolver::new)
}

pub async fn recover_and_seek(
    api: LinerApi,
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
        Err(_) => resolve_with_priority(&api, &track, &preferred_platform).await?,
    };
    if engine.current_epoch() != epoch {
        return Err("Прервано переключением трека".to_string());
    }
    let source_label = if stream.source == "soundcloud" {
        "SC".to_string()
    } else {
        "YT".to_string()
    };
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
    api: &LinerApi,
    track: &Track,
    preferred_platform: &str,
) -> Result<ResolvedRelayStream, String> {
    use vasyan_core::stream_resolver::PlatformPriority;

    let resolver = shared_stream_resolver();
    let priority = PlatformPriority::from_str_opt(true, preferred_platform);
    resolver.resolve_for_playback(api, track, priority).await
}
