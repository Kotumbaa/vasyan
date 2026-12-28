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
const RACE_HEAD_START: Duration = Duration::from_millis(160);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformPriority {
    Auto,
    YouTube,
    SoundCloud,
    Yandex,
}

impl PlatformPriority {
    pub fn from_str_opt(has_priority: bool, preferred: &str) -> Self {
        if !has_priority {
            return Self::Auto;
        }
        match preferred.to_ascii_lowercase().as_str() {
            "soundcloud" | "sc" => Self::SoundCloud,
            "youtube" | "yt" => Self::YouTube,
            "yandex" | "ym" | "yandex_music" => Self::Yandex,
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
        if priority == PlatformPriority::Yandex && crate::yandex_music::is_connected() {
            match tokio::time::timeout(
                Duration::from_secs(8),
                crate::yandex_music::resolve_track(api.http(), track),
            )
            .await
            {
                Ok(Ok(stream)) => return Ok(stream),
                Ok(Err(err)) => {
                    logger::log(
                        "resolver",
                        format!("Yandex Music miss for {}: {err}; falling back to YT/SC", track.id),
                    );
                }
                Err(_) => {
                    logger::log(
                        "resolver",
                        format!("Yandex Music timed out for {}; falling back to YT/SC", track.id),
                    );
                }
            }
        }
        let automatic = priority == PlatformPriority::Auto || priority == PlatformPriority::Yandex;
        let relay_first = track.id.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("sc:"))
            || priority == PlatformPriority::SoundCloud
            || (automatic && self.is_prefer_relay_active());
        let delay = if automatic { RACE_HEAD_START } else { Duration::from_millis(350) };
        let youtube = async {
            let result = tokio::time::timeout(
                Duration::from_secs(if verify_stream { 10 } else { 4 }),
                resolve_youtube_recording_with_probe(api, track, verify_stream, verify_probe),
            ).await.unwrap_or_else(|_| Err("Истекло время проверки YouTube".to_string()));
            if let Err(error) = &result {
                let lower = error.to_lowercase();
                if automatic
                    && [
                        "timed out",
                        "timeout",
                        "unreachable",
                        "network:",
                        "истекло время",
                        "403",
                        "forbidden",
                    ]
                    .iter()
                    .any(|message| lower.contains(*message))
                {
                    self.mark_prefer_relay();
                }
            }
            result
        };
        let relay = api.resolve_stream(track);
        if relay_first {
            first_success(delay, relay, youtube, |sc, yt| source_errors(yt, sc)).await
        } else {
            first_success(delay, youtube, relay, source_errors).await
        }
    }
}

// Keep the primary alive after its head start. Dropping the losing future cancels it.
async fn first_success<T>(
    delay: Duration,
    primary: impl std::future::Future<Output = Result<T, String>>,
    backup: impl std::future::Future<Output = Result<T, String>>,
    combine: impl FnOnce(String, String) -> String,
) -> Result<T, String> {
    tokio::pin!(primary, backup);
    match tokio::time::timeout(delay, &mut primary).await {
        Ok(Ok(stream)) => return Ok(stream),
        Ok(Err(e)) => return backup.await.map_err(|b| combine(e, b)),
        Err(_) => {}
    }
    tokio::select! {
        biased;
        result = &mut primary => match result {
            Ok(stream) => Ok(stream),
            Err(e) => backup.await.map_err(|b| combine(e, b)),
        },
        result = &mut backup => match result {
            Ok(stream) => Ok(stream),
            Err(b) => primary.await.map_err(|e| combine(e, b)),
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
            track.album.as_ref().is_some_and(|reference| !album.id.is_empty() && reference.id == album.id)
                || album_name
                    .as_ref()
                    .is_some_and(|name| !name.is_empty() && *name == normalize_name(&album.title))
        });
        let same_artists = track.artists.iter().map(|a| normalize_name(&a.name))
            .eq(candidate.artists.iter().map(|a| normalize_name(&a.name)));
        (!same_artists, !same_album, track.duration_ms.abs_diff(candidate.duration_ms))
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

    #[tokio::test]
    async fn staggered_sources() {
        let delay = Duration::from_secs(60);
        let fast = first_success(delay, async { Ok(1) }, async { panic!("unexpected backup") }, source_errors);
        assert_eq!(fast.await, Ok(1));
        let fail = first_success(delay, async { Err("a".into()) }, async { Ok(2) }, source_errors);
        assert_eq!(tokio::time::timeout(Duration::from_secs(1), fail).await.unwrap(), Ok(2));
        let start = Instant::now();
        let slow = first_success(RACE_HEAD_START, std::future::pending(), async { Ok(3) }, source_errors);
        assert_eq!(tokio::time::timeout(Duration::from_secs(2), slow).await.unwrap(), Ok(3));
        println!("Synthetic slow primary: {:?}", start.elapsed());
        let both = first_success::<()>(delay, async { Err("a".into()) }, async { Err("b".into()) }, source_errors);
        assert_eq!(both.await, Err(source_errors("a".into(), "b".into())));
    }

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

    #[test]
    fn platform_priority_parses_yandex_aliases() {
        assert_eq!(PlatformPriority::from_str_opt(true, "yandex"), PlatformPriority::Yandex);
        assert_eq!(PlatformPriority::from_str_opt(true, "ym"), PlatformPriority::Yandex);
        assert_eq!(PlatformPriority::from_str_opt(true, "yandex_music"), PlatformPriority::Yandex);
        assert_eq!(PlatformPriority::from_str_opt(false, "yandex"), PlatformPriority::Auto);
    }
}
