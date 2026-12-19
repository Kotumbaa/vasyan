use crate::api::LinerApi;
use crate::innertube;
use crate::logger;
use crate::models::{ResolvedRelayStream, Track};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_STREAM_CACHE_ENTRIES: usize = 50;
const CACHE_EXPIRY_MARGIN: Duration = Duration::from_secs(60);
const YT_CACHE_TTL: Duration = Duration::from_secs(5 * 3600);
const RELAY_CACHE_TTL: Duration = Duration::from_secs(12 * 60);
const RELAY_PREFERENCE_TTL: Duration = Duration::from_secs(5 * 60);
const RACE_HEAD_START: Duration = Duration::from_millis(600);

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
}

#[derive(Default)]
struct CacheState {
    entries: VecDeque<CachedEntry>,
    prefer_relay_until: Option<Instant>,
}

/// Unified cross-platform stream resolver with LRU URL cache, platform priority,
/// `sp:*` YouTube Music matching (penalizing remixes/covers), and fast YT-vs-Relay racing.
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
        api: &LinerApi,
        track: &Track,
        priority: PlatformPriority,
        verify_stream: bool,
    ) -> Result<ResolvedRelayStream, String> {
        if let Some(cached) = self.get_cached(&track.id) {
            return Ok(cached);
        }

        let resolved = self
            .resolve_uncached(api, track, priority, verify_stream)
            .await?;
        let ttl = if resolved.is_hls || resolved.source == "soundcloud" {
            RELAY_CACHE_TTL
        } else {
            YT_CACHE_TTL
        };
        self.put_cached(&track.id, resolved.clone(), ttl);
        Ok(resolved)
    }

    async fn resolve_uncached(
        &self,
        api: &LinerApi,
        track: &Track,
        priority: PlatformPriority,
        verify_stream: bool,
    ) -> Result<ResolvedRelayStream, String> {
        let id_lower = track.id.to_ascii_lowercase();

        // Native SoundCloud track IDs: relay first, YouTube Music search fallback.
        if id_lower.starts_with("sc:") {
            match api.resolve_stream(track).await {
                Ok(s) => return Ok(s),
                Err(relay_err) => {
                    logger::log(
                        "resolver",
                        format!("SC relay failed for {} ({relay_err}), trying YT Music", track.id),
                    );
                    return resolve_via_youtube_music_search(api, track, verify_stream)
                        .await
                        .map_err(|_| relay_err);
                }
            }
        }

        // Spotify-imported track IDs: respect SoundCloud priority if explicitly selected,
        // otherwise prefer YouTube Music (official audio, avoids SC remixes/covers).
        if id_lower.starts_with("sp:") {
            if priority == PlatformPriority::SoundCloud {
                match api.resolve_stream(track).await {
                    Ok(s) => return Ok(s),
                    Err(relay_err) => {
                        logger::log(
                            "resolver",
                            format!("Preferred SC failed for {} ({relay_err}), trying YT Music", track.id),
                        );
                        return resolve_via_youtube_music_search(api, track, verify_stream)
                            .await
                            .map_err(|_| relay_err);
                    }
                }
            }
            let timeout_dur = if verify_stream {
                Duration::from_secs(10)
            } else {
                Duration::from_secs(4)
            };
            match tokio::time::timeout(
                timeout_dur,
                resolve_via_youtube_music_search(api, track, verify_stream),
            )
            .await
            {
                Ok(Ok(yt)) => return Ok(yt),
                Ok(Err(e)) => {
                    logger::log(
                        "resolver",
                        format!("YT Music match failed for {} ({e}), falling back to relay", track.id),
                    );
                }
                Err(_) => {
                    logger::log(
                        "resolver",
                        format!("YT Music match timed out for {}, falling back to relay", track.id),
                    );
                }
            }
            return api.resolve_stream(track).await;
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
                        innertube::resolve_youtube_audio_with_options(
                            api.http(),
                            &track.id,
                            verify_stream,
                        )
                        .await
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
                    innertube::resolve_youtube_audio_with_options(
                        api.http(),
                        &track.id,
                        verify_stream,
                    ),
                )
                .await
                {
                    Ok(Ok(yt)) => Ok(yt),
                    Ok(Err(e)) => {
                        logger::log(
                            "resolver",
                            format!("Preferred YT failed for {} ({e}), falling back to relay", track.id),
                        );
                        api.resolve_stream(track).await
                    }
                    Err(_) => {
                        logger::log(
                            "resolver",
                            format!("Preferred YT timed out for {}, falling back to relay", track.id),
                        );
                        api.resolve_stream(track).await
                    }
                }
            }
            PlatformPriority::Auto => {
                if self.is_prefer_relay_active() {
                    if let Ok(s) = api.resolve_stream(track).await {
                        return Ok(s);
                    }
                    return innertube::resolve_youtube_audio_with_options(
                        api.http(),
                        &track.id,
                        verify_stream,
                    )
                    .await;
                }

                // 600ms head-start for direct YT; if slower, hedge with Worker relay in parallel.
                let yt_fut = innertube::resolve_youtube_audio_with_options(
                    api.http(),
                    &track.id,
                    verify_stream,
                );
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
                        api.resolve_stream(track).await
                    }
                    Err(_) => {
                        let relay_fut = api.resolve_stream(track);
                        tokio::pin!(relay_fut);
                        tokio::select! {
                            yt_res = &mut yt_fut => match yt_res {
                                Ok(yt) => Ok(yt),
                                Err(_) => {
                                    self.mark_prefer_relay();
                                    relay_fut.await
                                }
                            },
                            relay_res = &mut relay_fut => match relay_res {
                                Ok(r) => {
                                    self.mark_prefer_relay();
                                    Ok(r)
                                }
                                Err(relay_err) => {
                                    yt_fut.await.map_err(|_| relay_err)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn normalize_for_variant_match(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push(' ');
    let mut prev_space = true;
    for ch in text.chars().flat_map(|c| c.to_lowercase()) {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    if !prev_space {
        out.push(' ');
    }
    out
}

fn contains_variant_tag(padded_normalized: &str, tag: &str) -> bool {
    let needle = format!(" {tag} ");
    padded_normalized.contains(&needle)
}

/// Picks the best YouTube Music candidate for an `sp:*` / `sc:*` track by penalizing
/// unwanted remix/cover/slowed/live variants (matched on word boundaries) and preferring closest duration.
pub fn pick_best_youtube_match(track: &Track, candidates: Vec<Track>) -> Option<Track> {
    let orig_norm = normalize_for_variant_match(&track.title);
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
        "karaoke",
    ];
    candidates
        .into_iter()
        .filter(|c| c.id.len() == 11 && !c.id.starts_with("sp:") && !c.id.starts_with("sc:"))
        .min_by_key(|c| {
            let cand_norm = normalize_for_variant_match(&c.title);
            let penalty: u64 = unwanted
                .iter()
                .filter(|&&tag| {
                    contains_variant_tag(&cand_norm, tag) && !contains_variant_tag(&orig_norm, tag)
                })
                .count() as u64
                * 120_000;
            let diff = if track.duration_ms > 0 && c.duration_ms > 0 {
                track.duration_ms.abs_diff(c.duration_ms)
            } else {
                30_000
            };
            penalty + diff
        })
}

async fn resolve_via_youtube_music_search(
    api: &LinerApi,
    track: &Track,
    verify_stream: bool,
) -> Result<ResolvedRelayStream, String> {
    let artist = track.artist_names();
    let query = format!("{artist} {}", track.title).trim().to_string();
    if query.is_empty() {
        return Err("Empty query for YouTube Music match".to_string());
    }
    let candidates = api.search_tracks(&query).await?;
    let best = pick_best_youtube_match(track, candidates)
        .ok_or_else(|| "No YouTube Music match found".to_string())?;
    logger::log(
        "resolver",
        format!(
            "Matched {} ({}) -> YT {} ({})",
            track.id, track.title, best.id, best.title
        ),
    );
    innertube::resolve_youtube_audio_with_options(api.http(), &best.id, verify_stream).await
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
    fn pick_best_youtube_match_avoids_remix_and_matches_duration() {
        let orig = mk_track("sp:abc123", "My Song", 180_000);
        let candidates = vec![
            mk_track("aaaaaaaaaaa", "My Song (Slowed + Reverb)", 180_000),
            mk_track("bbbbbbbbbbb", "My Song (Remix)", 181_000),
            mk_track("ccccccccccc", "My Song", 182_000),
            mk_track("ddddddddddd", "My Song", 240_000),
        ];
        let best = pick_best_youtube_match(&orig, candidates).unwrap();
        assert_eq!(best.id, "ccccccccccc");
    }

    #[test]
    fn resolver_lru_cache_stores_and_invalidates() {
        let resolver = StreamResolver::new();
        let stream = ResolvedRelayStream {
            url: "https://example.com/audio.mp4".to_string(),
            is_hls: false,
            source: "youtube".to_string(),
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
    fn variant_matching_respects_word_boundaries() {
        for title in ["Alive", "Oliver", "Discover", "Delivery", "Recovery"] {
            let norm = normalize_for_variant_match(title);
            assert!(
                !contains_variant_tag(&norm, "live"),
                "{title} must not match 'live'"
            );
            assert!(
                !contains_variant_tag(&norm, "cover"),
                "{title} must not match 'cover'"
            );
        }
        assert!(contains_variant_tag(
            &normalize_for_variant_match("Song (Live at Wembley)"),
            "live"
        ));
        assert!(contains_variant_tag(
            &normalize_for_variant_match("Song - Acoustic Cover"),
            "cover"
        ));
        assert!(contains_variant_tag(
            &normalize_for_variant_match("Song [Sped Up]"),
            "sped up"
        ));
    }
}
