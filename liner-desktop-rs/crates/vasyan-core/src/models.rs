use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthUser {
    pub id: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthSession {
    pub access_token: String,
    pub refresh_token: String,
    #[serde(default)]
    pub expires_at: i64,
    #[serde(default)]
    pub user: Option<AuthUser>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cover {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackArtist {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackAlbum {
    pub id: String,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artists: Vec<TrackArtist>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<TrackAlbum>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub cover: Option<Cover>,
}

impl Track {
    pub fn artist_names(&self) -> String {
        if self.artists.is_empty() {
            "Неизвестный артист".to_string()
        } else {
            self.artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopularTrackEntry {
    pub track: Track,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopularTracksResponse {
    #[serde(default)]
    pub items: Vec<PopularTrackEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyMixItem {
    #[allow(dead_code)]
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyMixesResponse {
    #[serde(default)]
    pub items: Vec<DailyMixItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveResponse {
    #[serde(default)]
    pub items: Vec<Track>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LikedTrackEntry {
    pub track: Track,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LikedTracksPage {
    #[serde(default)]
    pub items: Vec<LikedTrackEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPlaylist {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub track_count: usize,
    #[serde(default)]
    pub cover_urls: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistsResponse {
    #[serde(default)]
    pub items: Vec<UserPlaylist>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistTrackEntry {
    pub track: Track,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPlaylistDetailsResponse {
    #[serde(default)]
    pub items: Vec<PlaylistTrackEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchItem {
    #[serde(rename = "type", default)]
    pub item_type: String,
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub artists: Vec<TrackArtist>,
    #[serde(default)]
    pub album: Option<TrackAlbum>,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub cover: Option<Cover>,
}

impl SearchItem {
    pub fn into_track(self) -> Option<Track> {
        if self.item_type == "track" {
            Some(Track {
                id: self.id,
                title: self.title,
                artists: self.artists,
                album: self.album,
                duration_ms: self.duration_ms,
                cover: self.cover,
            })
        } else {
            None
        }
    }

    pub fn into_artist(self) -> Option<ArtistSearchHit> {
        if self.item_type == "artist" && !self.id.is_empty() {
            let display = if self.name.is_empty() {
                self.title
            } else {
                self.name
            };
            Some(ArtistSearchHit {
                id: self.id,
                name: display,
                cover: self.cover,
            })
        } else {
            None
        }
    }

    pub fn into_album(self) -> Option<AlbumSearchHit> {
        if self.item_type == "album" && !self.id.is_empty() {
            Some(AlbumSearchHit {
                id: self.id,
                title: self.title,
                artists: self.artists,
                year: self.year,
                cover: self.cover,
            })
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
pub struct ArtistSearchHit {
    pub id: String,
    pub name: String,
    pub cover: Option<Cover>,
}

#[derive(Debug, Clone)]
pub struct AlbumSearchHit {
    pub id: String,
    pub title: String,
    pub artists: Vec<TrackArtist>,
    pub year: Option<u32>,
    pub cover: Option<Cover>,
}

impl AlbumSearchHit {
    pub fn artist_names(&self) -> String {
        join_artist_names(&self.artists)
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchBundle {
    pub tracks: Vec<Track>,
    pub artists: Vec<ArtistSearchHit>,
    pub albums: Vec<AlbumSearchHit>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistAlbum {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub cover: Option<Cover>,
    #[serde(default)]
    pub explicit: Option<bool>,
    #[serde(default)]
    pub total_tracks: Option<usize>,
    #[serde(default)]
    pub track_count: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRelease {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub cover: Option<Cover>,
    #[serde(default)]
    pub explicit: Option<bool>,
    #[serde(default)]
    pub total_tracks: Option<usize>,
    #[serde(default)]
    pub track_count: Option<usize>,
    #[serde(default)]
    pub release_type: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetails {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub cover: Option<Cover>,
    #[serde(default)]
    pub monthly_listeners: Option<String>,
    #[serde(default)]
    pub followers: Option<u64>,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub genius_image_url: Option<String>,
    #[serde(default)]
    pub genius_aka: Option<Vec<String>>,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub albums: Vec<ArtistAlbum>,
    #[serde(default)]
    pub singles: Vec<ArtistRelease>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDetails {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artists: Vec<TrackArtist>,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub cover: Option<Cover>,
    #[serde(default)]
    pub track_count: Option<usize>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub tracks: Vec<Track>,
}

impl AlbumDetails {
    pub fn artist_names(&self) -> String {
        join_artist_names(&self.artists)
    }

    pub fn total_duration_ms(&self) -> u64 {
        self.duration_ms
            .filter(|&d| d > 0)
            .unwrap_or_else(|| self.tracks.iter().map(|t| t.duration_ms).sum())
    }
}

pub fn join_artist_names(artists: &[TrackArtist]) -> String {
    if artists.is_empty() {
        "Неизвестный артист".to_string()
    } else {
        artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    #[serde(default)]
    pub items: Vec<SearchItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedRelayStream {
    pub url: String,
    #[serde(default)]
    pub is_hls: bool,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub loudness_db: Option<f32>,
    #[serde(default)]
    pub content_length: Option<u64>,
    #[serde(default)]
    pub user_agent: Option<String>,
}

pub fn format_duration(ms: u64) -> String {
    if ms == 0 {
        return "0:00".to_string();
    }
    let total_sec = ms / 1000;
    let min = total_sec / 60;
    let sec = total_sec % 60;
    format!("{min}:{sec:02}")
}

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time_ms: Option<u64>,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsPayload {
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub content: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsCandidate {
    pub lyrics: LyricsPayload,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsSearchResponse {
    pub candidate: Option<LyricsCandidate>,
}

fn parse_lrc_timestamp_ms(tag: &str) -> Option<u64> {
    let (m_str, rest) = tag.split_once(':')?;
    let mins: u64 = m_str.trim().parse().ok()?;
    let (secs, frac_ms) = if let Some((s_str, f_str)) = rest.split_once('.') {
        let s: u64 = s_str.trim().parse().ok()?;
        let digits: String = f_str.chars().take(3).collect();
        let ms = match digits.len() {
            0 => 0,
            1 => digits.parse::<u64>().ok()? * 100,
            2 => digits.parse::<u64>().ok()? * 10,
            _ => digits.parse::<u64>().ok()?,
        };
        (s, ms)
    } else {
        (rest.trim().parse::<u64>().ok()?, 0)
    };
    Some(mins * 60_000 + secs * 1_000 + frac_ms)
}

pub fn parse_lyrics_lines(format: &str, content: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    let is_lrc = format.eq_ignore_ascii_case("lrc");

    for raw in content.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if is_lrc && trimmed.starts_with('[') {
            if let Some(end_idx) = trimmed.find(']') {
                let tag = &trimmed[1..end_idx];
                if let Some(ms) = parse_lrc_timestamp_ms(tag) {
                    let body = trimmed[end_idx + 1..].trim();
                    if !body.is_empty() {
                        lines.push(LyricLine {
                            time_ms: Some(ms),
                            text: body.to_string(),
                        });
                    }
                    continue;
                }
                // Skip non-timestamp LRC metadata tags like [ti:...], [ar:...]
                if tag.contains(':') {
                    continue;
                }
            }
        }
        lines.push(LyricLine {
            time_ms: None,
            text: trimmed.to_string(),
        });
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_artist_and_album_details() {
        let artist_json = r#"{
            "type": "artist",
            "id": "UC123",
            "name": "Test Artist",
            "verified": true,
            "monthlyListeners": "1.2M",
            "geniusAka": null,
            "tracks": [{ "id": "v1", "title": "Song 1", "artists": [{ "id": "UC123", "name": "Test Artist" }], "album": { "id": "MPREb1", "title": "Album 1" }, "durationMs": 180000 }],
            "albums": [{ "id": "MPREb1", "title": "Album 1", "year": 2024 }],
            "singles": [{ "id": "MPREb2", "title": "Single 1", "year": 2025, "releaseType": "single" }]
        }"#;
        let artist: ArtistDetails = serde_json::from_str(artist_json).unwrap();
        assert_eq!(artist.name, "Test Artist");
        assert!(artist.verified);
        assert_eq!(
            artist.tracks[0].album.as_ref().map(|a| a.id.as_str()),
            Some("MPREb1")
        );
        assert_eq!(artist.albums.len(), 1);
        assert_eq!(artist.singles.len(), 1);

        let album_json = r#"{
            "type": "album",
            "id": "MPREb1",
            "title": "Album 1",
            "artists": [{ "id": "UC123", "name": "Test Artist" }],
            "year": 2024,
            "tracks": [{ "id": "v1", "title": "Song 1", "artists": [{ "id": "UC123", "name": "Test Artist" }], "durationMs": 180000 }]
        }"#;
        let album: AlbumDetails = serde_json::from_str(album_json).unwrap();
        assert_eq!(album.total_duration_ms(), 180_000);
        assert_eq!(album.artist_names(), "Test Artist");
    }

    #[test]
    fn test_parse_lrc_and_plain_lyrics() {
        let lrc = "[ti:Test]\n[00:12.34] First line\n[01:05.5] Second line\n";
        let parsed = parse_lyrics_lines("lrc", lrc);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].time_ms, Some(12_340));
        assert_eq!(parsed[0].text, "First line");
        assert_eq!(parsed[1].time_ms, Some(65_500));
        assert_eq!(parsed[1].text, "Second line");

        let plain = parse_lyrics_lines("plain", "Line one\n\nLine two");
        assert_eq!(plain.len(), 2);
        assert_eq!(plain[0].time_ms, None);
        assert_eq!(plain[1].text, "Line two");
    }
}
