use std::time::Duration;
use vasyan_core::api::LinerApi;
use vasyan_core::audio::{
    effective_audio_volume, normalization_gain, play_cached_bytes, prepare_and_play,
    ActiveStreamSource, AudioEngine,
};
use vasyan_core::innertube;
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
                if !cancelled && !retried_relay && stream_source == "youtube" {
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

async fn resolve_sp_via_youtube_search(
    api: &LinerApi,
    track: &Track,
) -> Result<ResolvedRelayStream, String> {
    let artist = track
        .artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let query = format!("{artist} {}", track.title).trim().to_string();
    if query.is_empty() {
        return Err("Empty query for sp: track".to_string());
    }
    let candidates = api.search_tracks(&query).await?;
    let orig_lower = track.title.to_lowercase();
    let unwanted = [
        "remix",
        "cover",
        "slowed",
        "reverb",
        "sped up",
        "nightcore",
        "8d",
        "live",
        "instrumental",
    ];
    let best = candidates
        .into_iter()
        .filter(|c| c.id.len() == 11 && !c.id.starts_with("sp:") && !c.id.starts_with("sc:"))
        .min_by_key(|c| {
            let tl = c.title.to_lowercase();
            let penalty: u64 = unwanted
                .iter()
                .filter(|&&tag| tl.contains(tag) && !orig_lower.contains(tag))
                .count() as u64
                * 120_000;
            let diff = if track.duration_ms > 0 && c.duration_ms > 0 {
                track.duration_ms.abs_diff(c.duration_ms)
            } else {
                30_000
            };
            penalty + diff
        })
        .ok_or_else(|| "No YouTube Music match".to_string())?;
    logger::log(
        "player",
        format!("Matched {} ({}) -> YT {} ({})", track.id, track.title, best.id, best.title),
    );
    innertube::resolve_youtube_audio(api.http(), &best.id).await
}

async fn resolve_with_priority(
    api: &LinerApi,
    track: &Track,
    preferred_platform: &str,
) -> Result<ResolvedRelayStream, String> {
    if preferred_platform == "soundcloud" || track.id.starts_with("sc:") {
        match api.resolve_stream(track).await {
            Ok(s) => return Ok(s),
            Err(e) => {
                logger::log("player", format!("SoundCloud/Relay failed ({e}), trying YT"));
            }
        }
        return if track.id.starts_with("sp:") || track.id.starts_with("sc:") {
            resolve_sp_via_youtube_search(api, track).await
        } else {
            innertube::resolve_youtube_audio(api.http(), &track.id).await
        };
    }

    if track.id.starts_with("sp:") {
        match tokio::time::timeout(
            Duration::from_secs(6),
            resolve_sp_via_youtube_search(api, track),
        )
        .await
        {
            Ok(Ok(yt)) => return Ok(yt),
            Ok(Err(e)) => {
                logger::log(
                    "player",
                    format!("YouTube Music match failed for {} ({e}), falling back to relay", track.id),
                );
            }
            Err(_) => {
                logger::log(
                    "player",
                    format!("YouTube Music match timed out for {}, falling back to relay", track.id),
                );
            }
        }
        return api.resolve_stream(track).await;
    }

    let yt_fut = innertube::resolve_youtube_audio(api.http(), &track.id);
    match tokio::time::timeout(Duration::from_secs(6), yt_fut).await {
        Ok(Ok(yt)) => Ok(yt),
        Ok(Err(e)) => {
            logger::log("player", format!("YouTube failed ({e}), falling back to relay"));
            api.resolve_stream(track).await
        }
        Err(_) => {
            logger::log("player", "YouTube timed out (6s), falling back to relay");
            api.resolve_stream(track).await
        }
    }
}
