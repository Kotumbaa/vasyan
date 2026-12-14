use vasyan_core::api::LinerApi;
use vasyan_core::audio::{
    effective_audio_volume, normalization_gain, play_cached_bytes, prepare_and_play,
    ActiveStreamSource, AudioEngine,
};
use vasyan_core::logger;
use vasyan_core::models::{ResolvedRelayStream, Track};
use vasyan_core::storage;

pub struct PlayTrackOutcome {
    pub epoch: u64,
    pub track_id: String,
    pub source_label: String,
    pub norm_gain: f32,
    pub duration_ms: u64,
    pub active_stream: Option<ActiveStreamSource>,
    pub measured_loudness: Option<f32>,
    pub result: Result<(), String>,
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
) -> PlayTrackOutcome {
    let track_id = track.id.clone();
    let track_dur = track.duration_ms;

    let cached_opt = tokio::task::spawn_blocking({
        let id = track_id.clone();
        move || storage::load_cached_audio(&id)
    })
    .await
    .ok()
    .flatten();

    if let Some(cached_bytes) = cached_opt {
        let norm_gain = normalization_gain(known_loudness);
        let effective_vol = effective_audio_volume(user_vol, norm_gain);
        match play_cached_bytes(
            engine.clone(),
            cached_bytes,
            epoch,
            effective_vol,
            track_dur,
            known_loudness.is_none(),
        )
        .await
        {
            Ok((src, resolved_dur, measured)) => {
                let final_measured = if known_loudness.is_none() {
                    if let Some(db) = measured {
                        let rep_api = api.clone();
                        let rep_id = track_id.clone();
                        tokio::spawn(async move {
                            rep_api.report_track_loudness(&rep_id, db).await;
                        });
                    }
                    measured
                } else {
                    None
                };
                return PlayTrackOutcome {
                    epoch,
                    track_id,
                    source_label: "CACHE".to_string(),
                    norm_gain: normalization_gain(known_loudness.or(measured)),
                    duration_ms: resolved_dur.max(track_dur),
                    active_stream: Some(src),
                    measured_loudness: final_measured,
                    result: Ok(()),
                };
            }
            Err(e) => {
                logger::log("cache", format!("Cached decode failed ({track_id}): {e}"));
            }
        }
    }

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
                result: Err(e),
            };
        }
    };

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

        match prepare_and_play(
            api.http().clone(),
            engine.clone(),
            current_stream,
            epoch,
            effective_vol,
            track_dur,
            initial_loudness.is_none(),
        )
        .await
        {
            Ok((src, resolved_dur, measured, prog_bytes)) => {
                if let Some(bytes) = prog_bytes {
                    let save_id = track_id.clone();
                    tokio::task::spawn_blocking(move || {
                        storage::save_cached_audio(&save_id, &bytes, cache_max_mb);
                    });
                }
                let store_db = if initial_loudness.is_some() {
                    resolved_loudness
                } else {
                    if let Some(db) = measured {
                        let rep_api = api.clone();
                        let rep_id = track_id.clone();
                        tokio::spawn(async move {
                            rep_api.report_track_loudness(&rep_id, db).await;
                        });
                    }
                    measured
                };
                return PlayTrackOutcome {
                    epoch,
                    track_id,
                    source_label,
                    norm_gain: normalization_gain(initial_loudness.or(measured)),
                    duration_ms: resolved_dur.max(track_dur),
                    active_stream: Some(src),
                    measured_loudness: store_db,
                    result: Ok(()),
                };
            }
            Err(e) => {
                let cancelled = e == "Прервано переключением трека";
                if !cancelled && stream_source == "youtube" {
                    shared_stream_resolver().invalidate(&track.id);
                    if !retried_yt {
                        retried_yt = true;
                        logger::log(
                            "player",
                            format!("YouTube stream failed ({e}), retrying fresh YouTube resolve"),
                        );
                        if let Ok(fresh) =
                            resolve_with_priority(&api, &track, &preferred_platform).await
                        {
                            current_stream = fresh;
                            continue;
                        }
                    }
                    if !retried_relay {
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
                    result: Err(e),
                };
            }
        }
    }
}

fn shared_stream_resolver() -> &'static vasyan_core::stream_resolver::StreamResolver {
    use std::sync::OnceLock;
    use vasyan_core::stream_resolver::StreamResolver;

    static RESOLVER: OnceLock<StreamResolver> = OnceLock::new();
    RESOLVER.get_or_init(StreamResolver::new)
}

async fn resolve_with_priority(
    api: &LinerApi,
    track: &Track,
    preferred_platform: &str,
) -> Result<ResolvedRelayStream, String> {
    use vasyan_core::stream_resolver::PlatformPriority;

    let resolver = shared_stream_resolver();
    let priority = PlatformPriority::from_str_opt(true, preferred_platform);
    resolver.resolve(api, track, priority, true).await
}
