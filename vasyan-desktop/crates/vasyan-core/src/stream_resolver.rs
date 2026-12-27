use crate::api::VasyanApi;
use crate::innertube;
use crate::logger;
use crate::models::{ResolvedRelayStream, Track};
use crate::recording::{check_duration, durations_match, normalize_name};
use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_STREAM_CACHE_ENTRIES: usize = 50;
const CACHE_EXPIRY_MARGIN: Duration = Duration::from_secs(60);
const YT_CACHE_TTL: Duration = Duration::from_secs(5 * 3600);
const RELAY_CACHE_TTL: Duration = Duration::from_secs(12 * 60);
const RELAY_PREFERENCE_TTL: Duration = Duration::from_secs(5 * 60);
const RACE_HEAD_START: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformPriority {
    Auto,
    YouTube,
    SoundCloud,
}

impl PlatformPriority {
    pub fn from_str_opt(has_priority: bool, preferred: &str) -> Self {
        if !has_priority {
            return Self::Auto;
        }
        match preferred.to_ascii_lowercase().as_str() {
            "soundcloud" | "sc" => Self::SoundCloud,
            "youtube" | "yt" => Self::YouTube,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone)]
struct CachedEntry {
    track_id: String,
    stream: ResolvedRelayStream,
    expires_at: Instant,
    visitor_gen: u64,
}

#[derive(Default)]
struct CacheState {
    entries: VecDeque<CachedEntry>,
    prefer_relay_until: Option<Instant>,
}

/// Cross-platform stream resolver with recording checks, an LRU URL cache and platform priority.
#[derive(Default)]
pub struct StreamResolver {
    state: Mutex<CacheState>,
}

impl StreamResolver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_cached(&self, track_id: &str) -> Option<ResolvedRelayStream> {
        let now = Instant::now();
        let mut guard = self.state.lock().ok()?;
        let pos = guard.entries.iter().position(|e| e.track_id == track_id)?;
        let entry = guard.entries.remove(pos)?;
        if entry.expires_at > now + CACHE_EXPIRY_MARGIN {
            if entry.stream.source == "youtube"
                && entry.visitor_gen != innertube::visitor_generation()
            {
                return None;
            }
            let stream = entry.stream.clone();
            guard.entries.push_back(entry);
            Some(stream)
        } else {
            None
        }
    }

    pub fn put_cached(&self, track_id: &str, stream: ResolvedRelayStream, ttl: Duration) {
        if let Ok(mut guard) = self.state.lock() {
            guard.entries.retain(|e| e.track_id != track_id);
            while guard.entries.len() >= MAX_STREAM_CACHE_ENTRIES {
                guard.entries.pop_front();
            }
            guard.entries.push_back(CachedEntry {
                track_id: track_id.to_string(),
                stream,
                expires_at: Instant::now() + ttl,
                visitor_gen: innertube::visitor_generation(),
            });
        }
    }

    pub fn invalidate(&self, track_id: &str) {
        if let Ok(mut guard) = self.state.lock() {
            guard.entries.retain(|e| e.track_id != track_id);
        }
    }

    pub fn clear_cache(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.entries.clear();
            guard.prefer_relay_until = None;
        }
    }

    pub fn mark_prefer_relay(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.prefer_relay_until = Some(Instant::now() + RELAY_PREFERENCE_TTL);
        }
    }

    fn is_prefer_relay_active(&self) -> bool {
        self.state
            .lock()
            .ok()
            .and_then(|g| g.prefer_relay_until)
            .map(|until| Instant::now() < until)
            .unwrap_or(false)
    }

    pub async fn resolve(
        &self,
        api: &VasyanApi,
        track: &Track,
        priority: PlatformPriority,
        verify_stream: bool,
    ) -> Result<ResolvedRelayStream, String> {
        self.resolve_inner(api, track, priority, verify_stream, verify_stream)
            .await
    }

    /// Resolves a stream for immediate playback or prefetch without the redundant 1 KiB
    /// googlevideo probe, since the actual download immediately validates the URL.
    pub async fn resolve_for_playback(
        &self,
        api: &VasyanApi,
        track: &Track,
        priority: PlatformPriority,
    ) -> Result<ResolvedRelayStream, String> {
        self.resolve_inner(api, track, priority, true, false).await
    }

    async fn resolve_inner(
        &self,
        api: &VasyanApi,
        track: &Track,
        priority: PlatformPriority,
        verify_stream: bool,
        verify_probe: bool,
    ) -> Result<ResolvedRelayStream, String> {
        if let Some(cached) = self.get_cached(&track.id) {
            if check_duration(track.duration_ms, cached.duration_ms).is_ok() {
                return Ok(cached);
            }
            self.invalidate(&track.id);
        }

        let resolved = self.resolve_uncached(api, track, priority, verify_stream, verify_probe).await?;
        let ttl = if resolved.is_hls || resolved.source != "youtube" {
            RELAY_CACHE_TTL
        } else {
            YT_CACHE_TTL
        };
        self.put_cached(&track.id, resolved.clone(), ttl);
        Ok(resolved)
    }

    async fn resolve_uncached(
        &self,
        api: &VasyanApi,
        track: &Track,
        priority: PlatformPriority,
        verify_stream: bool,
        verify_probe: bool,
    ) -> Result<ResolvedRelayStream, String> {
        let id_lower = track.id.to_ascii_lowercase();

        // Native SoundCloud track IDs: relay first, YouTube Music search fallback.
        if id_lower.starts_with("sc:") && priority != PlatformPriority::Auto {
            match api.resolve_stream(track).await {
                Ok(s) => return Ok(s),
                Err(relay_err) => {
                    logger::log(
                        "resolver",
                        format!("SC relay failed for {} ({relay_err}), trying YT Music", track.id),
                    );
                    return resolve_via_youtube_music_search(api, track, verify_probe, None)
                        .await
                        .map_err(|yt_err| source_errors(yt_err, relay_err));
                }
            }
        }

        // Spotify-imported track IDs: respect SoundCloud priority if explicitly selected,
        // otherwise prefer YouTube Music (official audio, avoids SC remixes/covers).
        if id_lower.starts_with("sp:") && priority != PlatformPriority::Auto {
            if priority == PlatformPriority::SoundCloud {
                match api.resolve_stream(track).await {
                    Ok(s) => return Ok(s),
                    Err(relay_err) => {
                        logger::log(
                            "resolver",
                            format!("Preferred SC failed for {} ({relay_err}), trying YT Music", track.id),
                        );
                        return resolve_via_youtube_music_search(api, track, verify_probe, None)
                            .await
                            .map_err(|yt_err| source_errors(yt_err, relay_err));
                    }
                }
            }
            let timeout_dur = if verify_stream {
                Duration::from_secs(10)
            } else {
                Duration::from_secs(4)
            };
            let yt_err = match tokio::time::timeout(
                timeout_dur,
                resolve_via_youtube_music_search(api, track, verify_probe, None),
            )
            .await
            {
                Ok(Ok(yt)) => return Ok(yt),
                Ok(Err(e)) => {
                    logger::log(
                        "resolver",
                        format!("YT Music match failed for {} ({e}), falling back to relay", track.id),
                    );
                    e
                }
                Err(_) => {
                    logger::log(
                        "resolver",
                        format!("YT Music match timed out for {}, falling back to relay", track.id),
                    );
                    "Истекло время проверки YouTube Music".to_string()
                }
            };
            return api
                .resolve_stream(track)
                .await
                .map_err(|relay_err| source_errors(yt_err, relay_err));
        }

        // Standard YouTube video ID.
        match priority {
            PlatformPriority::SoundCloud => {
                match api.resolve_stream(track).await {
                    Ok(s) => Ok(s),
                    Err(relay_err) => {
                        logger::log(
                            "resolver",
                            format!("Preferred SC failed for {} ({relay_err}), trying YT", track.id),
                        );
                        resolve_youtube_recording_with_probe(api, track, verify_stream, verify_probe)
                            .await
                            .map_err(|yt_err| source_errors(yt_err, relay_err))
                    }
                }
            }
            PlatformPriority::YouTube => {
                let yt_timeout = if verify_stream {
                    Duration::from_secs(10)
                } else {
                    Duration::from_secs(3)
                };
                match tokio::time::timeout(
                    yt_timeout,
                    resolve_youtube_recording_with_probe(api, track, verify_stream, verify_probe),
                )
                .await
                {
                    Ok(Ok(yt)) => Ok(yt),
                    Ok(Err(e)) => {
                        logger::log(
                            "resolver",
                            format!("Preferred YT failed for {} ({e}), falling back to relay", track.id),
                        );
                        api.resolve_stream(track)
                            .await
                            .map_err(|relay_err| source_errors(e, relay_err))
                    }
                    Err(_) => {
                        logger::log(
                            "resolver",
                            format!("Preferred YT timed out for {}, falling back to relay", track.id),
                        );
                        api.resolve_stream(track).await.map_err(|relay_err| {
                            source_errors("Истекло время проверки YouTube".to_string(), relay_err)
                        })
                    }
                }
            }
            PlatformPriority::Auto => {
                // Keep native SC IDs first, but don't block a matching recording on a slow relay.
                if id_lower.starts_with("sc:") || self.is_prefer_relay_active() {
                    let relay = api.resolve_stream(track);
                    tokio::pin!(relay);
                    let yt = resolve_youtube_recording_with_probe(api, track, verify_stream, verify_probe);
                    tokio::pin!(yt);
                    match tokio::time::timeout(RACE_HEAD_START, &mut relay).await {
                        Ok(Ok(stream)) => return Ok(stream),
                        Ok(Err(err)) => return yt.await.map_err(|e| source_errors(e, err)),
                        Err(_) => {}
                    }
                    return tokio::select! {
                        result = &mut relay => match result {
                            Ok(stream) => Ok(stream),
                            Err(err) => yt.await.map_err(|e| source_errors(e, err)),
                        },
                        result = &mut yt => match result {
                            Ok(stream) => Ok(stream),
                            Err(err) => relay.await.map_err(|e| source_errors(err, e)),
                        },
                    };
                }

                let yt_fut =
                    resolve_youtube_recording_with_probe(api, track, verify_stream, verify_probe);
                tokio::pin!(yt_fut);

                match tokio::time::timeout(RACE_HEAD_START, &mut yt_fut).await {
                    Ok(Ok(yt)) => Ok(yt),
                    Ok(Err(err)) => {
                        let lower = err.to_ascii_lowercase();
                        if lower.contains("timed out")
                            || lower.contains("timeout")
                            || lower.contains("unreachable")
                            || lower.contains("network:")
                        {
                            self.mark_prefer_relay();
                        }
                        api.resolve_stream(track)
                            .await
                            .map_err(|relay_err| source_errors(err, relay_err))
                    }
                    Err(_) => {
                        let relay_fut = api.resolve_stream(track);
                        tokio::pin!(relay_fut);
                        tokio::select! {
                            yt_res = &mut yt_fut => match yt_res {
                                Ok(yt) => Ok(yt),
                                Err(yt_err) => relay_fut.await.map_err(|relay_err| source_errors(yt_err, relay_err)),
                            },
                            relay_res = &mut relay_fut => match relay_res {
                                Ok(r) => {
                                    self.mark_prefer_relay();
                                    Ok(r)
                                }
                                Err(relay_err) => {
                                    yt_fut.await.map_err(|yt_err| source_errors(yt_err, relay_err))
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn source_errors(youtube: String, soundcloud: String) -> String {
    format!("YouTube ({youtube}), SoundCloud ({soundcloud})")
}

fn youtube_recording_candidates(
    track: &Track,
    candidates: Vec<Track>,
    excluded_id: Option<&str>,
) -> Vec<Track> {
    let title = normalize_name(&track.title);
    let artist = track
        .artists
        .first()
        .map_or_else(String::new, |a| normalize_name(&a.name));
    if title.is_empty() || artist.is_empty() || track.duration_ms == 0 {
        return Vec::new();
    }

    let album_name = track.album.as_ref().map(|album| normalize_name(&album.title));
    let mut seen = HashSet::new();
    let mut matched: Vec<_> = candidates
        .into_iter()
        .filter(|candidate| {
            let Ok(id) = innertube::normalize_video_id(&candidate.id) else {
                return false;
            };
            Some(id) != excluded_id
                && durations_match(track.duration_ms, candidate.duration_ms)
                && normalize_name(&candidate.title) == title
                && candidate
                    .artists
                    .first()
                    .is_some_and(|a| normalize_name(&a.name) == artist)
                && seen.insert(id.to_string())
        })
        .collect();
    matched.sort_by_key(|candidate| {
        let same_album = candidate.album.as_ref().is_some_and(|album| {
            track.album.as_ref().is_some_and(|reference| reference.id == album.id)
                || album_name
                    .as_ref()
                    .is_some_and(|name| !name.is_empty() && *name == normalize_name(&album.title))
        });
        (!same_album, track.duration_ms.abs_diff(candidate.duration_ms))
    });
    matched
}

pub async fn resolve_youtube_recording(
    api: &VasyanApi,
    track: &Track,
    verify_stream: bool,
) -> Result<ResolvedRelayStream, String> {
    resolve_youtube_recording_with_probe(api, track, verify_stream, verify_stream).await
}

pub async fn resolve_youtube_recording_with_probe(
    api: &VasyanApi,
    track: &Track,
    await_visitor: bool,
    verify_probe: bool,
) -> Result<ResolvedRelayStream, String> {
    let Ok(video_id) = innertube::normalize_video_id(&track.id) else {
        return resolve_via_youtube_music_search(api, track, verify_probe, None).await;
    };
    let direct = innertube::resolve_youtube_audio_with_probe(
        api.http(),
        video_id,
        await_visitor,
        verify_probe,
    )
    .await;
    let error = match direct {
        Ok(stream) => match check_duration(track.duration_ms, stream.duration_ms) {
            Ok(()) => return Ok(stream),
            Err(error) => error,
        },
        Err(error) if youtube_publication_unavailable(&error) => error,
        Err(error) => return Err(error),
    };

    logger::log("resolver", format!("Rejected YouTube {video_id}: {error}"));
    resolve_alternate_youtube_recording_with_probe(api, track, await_visitor, verify_probe, video_id)
        .await
        .map_err(|alternate_err| format!("{error} ({alternate_err})"))
}

fn youtube_publication_unavailable(error: &str) -> bool {
    error.split("playability=").skip(1).any(|message| {
        let reason = message.split(';').next().unwrap_or(message);
        matches!(
            reason.trim_end_matches([')', '.']),
            "The uploader has not made this video available in your country" | "This video is not available"
        )
    })
}

pub async fn resolve_alternate_youtube_recording(
    api: &VasyanApi,
    track: &Track,
    verify_stream: bool,
    rejected_id: &str,
) -> Result<ResolvedRelayStream, String> {
    resolve_alternate_youtube_recording_with_probe(
        api,
        track,
        verify_stream,
        verify_stream,
        rejected_id,
    )
    .await
}

pub async fn resolve_alternate_youtube_recording_with_probe(
    api: &VasyanApi,
    track: &Track,
    await_visitor: bool,
    verify_probe: bool,
    rejected_id: &str,
) -> Result<ResolvedRelayStream, String> {
    tokio::time::timeout(
        Duration::from_secs(if await_visitor { 10 } else { 4 }),
        resolve_via_youtube_music_search(api, track, verify_probe, Some(rejected_id)),
    )
    .await
    .map_err(|_| "Истекло время поиска альбомной записи".to_string())?
}

async fn resolve_via_youtube_music_search(
    api: &VasyanApi,
    track: &Track,
    verify_stream: bool,
    excluded_id: Option<&str>,
) -> Result<ResolvedRelayStream, String> {
    if track.duration_ms == 0 || track.artists.is_empty() || track.title.trim().is_empty() {
        return Err("Не хватает метаданных для поиска записи YouTube Music".to_string());
    }
    let artist = track.artist_names();
    let query = format!("{artist} {}", track.title).trim().to_string();
    let candidates = api.search_youtube_recordings(&query).await?;
    let matches = youtube_recording_candidates(track, candidates, excluded_id);
    logger::log("resolver", format!("Verified YouTube catalog candidates: {}", matches.len()));
    for candidate in matches.into_iter().take(3) {
        match innertube::resolve_youtube_audio_with_options(api.http(), &candidate.id, verify_stream).await {
            Ok(stream) if durations_match(track.duration_ms, stream.duration_ms) => {
                logger::log("resolver", format!("Matched {} -> YT {}", track.id, candidate.id));
                return Ok(stream);
            }
            Ok(_) => logger::log("resolver", "Rejected alternate: duration missing or mismatched"),
            Err(error) => logger::log("resolver", format!("YouTube {} unavailable: {error}", candidate.id)),
        }
    }
    Err("Подходящая запись на YouTube Music недоступна".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TrackArtist;

    fn mk_track(id: &str, title: &str, duration_ms: u64) -> Track {
        Track {
            id: id.to_string(),
            title: title.to_string(),
            artists: vec![TrackArtist {
                id: None,
                name: "Artist".to_string(),
            }],
            album: None,
            duration_ms,
            cover: None,
        }
    }

    #[test]
    fn youtube_fallback_searches_for_another_publication_after_a_regional_denial() {
        assert!(youtube_publication_unavailable(
            "YouTube Innertube failed (IOS: playability=The uploader has not made this video available in your country)",
        ));
        assert!(youtube_publication_unavailable("playability=This video is not available"));
        assert!(!youtube_publication_unavailable("playability=Sign in to confirm your age"));
        assert!(!youtube_publication_unavailable("playability=This video is not available in Restricted Mode"));
        assert!(!youtube_publication_unavailable("network: connection timed out"));
    }

    #[test]
    fn pick_best_youtube_match_avoids_remix_and_matches_duration() {
        let orig = mk_track("sp:abc123", "My Song", 180_000);
        let candidates = vec![
            mk_track("aaaaaaaaaaa", "My Song (Slowed + Reverb)", 180_000),
            mk_track("bbbbbbbbbbb", "My Song (Remix)", 181_000),
            mk_track("ccccccccccc", "My Song", 182_000),
            mk_track("ddddddddddd", "My Song", 240_000),
        ];
        let matches = youtube_recording_candidates(&orig, candidates, None);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].id, "ccccccccccc");
    }

    #[test]
    fn resolver_lru_cache_stores_and_invalidates() {
        let resolver = StreamResolver::new();
        let stream = ResolvedRelayStream {
            url: "https://example.com/audio.mp4".to_string(),
            is_hls: false,
            source: "youtube".to_string(),
            recording_id: Some("vid12345678".to_string()),
            duration_ms: 179_000,
            loudness_db: Some(-7.0),
            content_length: Some(12345),
            user_agent: None,
        };
        resolver.put_cached("vid12345678", stream.clone(), Duration::from_secs(300));
        assert_eq!(
            resolver.get_cached("vid12345678").unwrap().url,
            "https://example.com/audio.mp4"
        );
        resolver.invalidate("vid12345678");
        assert!(resolver.get_cached("vid12345678").is_none());
    }

    #[test]
    fn music_search_checks_recording_identity_and_skips_rejected_video() {
        let track = mk_track("aaaaaaaaaaa", "Night , Blooming Jasmine .", 179_000);
        let mut cover = mk_track("bbbbbbbbbbb", "Night, Blooming Jasmine", 179_000);
        cover.artists[0].name = "Another artist".to_string();
        let candidates = vec![
            track.clone(),
            cover,
            mk_track("ccccccccccc", "Another song", 179_000),
            mk_track("ddddddddddd", "Night, Blooming Jasmine", 234_000),
            mk_track("eeeeeeeeeee", "Night, Blooming Jasmine (Remix)", 179_000),
            mk_track("fffffffffff", "Night, Blooming Jasmine", 0),
            mk_track("17KKWcvAc3w", "Night, Blooming Jasmine", 179_500),
        ];
        let matches = youtube_recording_candidates(&track, candidates, Some(&track.id));
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].id, "17KKWcvAc3w");
        assert!(check_duration(track.duration_ms, 234_638).is_err());
        assert!(check_duration(track.duration_ms, 178_500).is_ok());
    }
}
