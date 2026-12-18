use crate::models::{
    parse_lyrics_lines, AlbumDetails, ArtistDetails, AuthSession, DailyMixItem, DailyMixesResponse,
    LikedTracksPage, LyricLine, LyricsSearchResponse, PlaylistTrackEntry, PlaylistsResponse,
    PopularTracksResponse, ResolvedRelayStream, SearchBundle, SearchResponse, Track, UserPlaylist,
    UserPlaylistDetailsResponse, WaveResponse,
};
use crate::storage;
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::error::Error as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, RwLock};

pub const DEFAULT_API_BASE_URL: &str = "https://vasyan-worker.vasyan.workers.dev";

fn format_net_err(prefix: &str, err: &reqwest::Error) -> String {
    let mut details = Vec::new();
    let mut src = err.source();
    while let Some(s) = src {
        details.push(s.to_string());
        src = s.source();
    }
    if details.is_empty() {
        format!("{prefix}: {err}")
    } else {
        format!("{prefix}: {err} ({})", details.join(" -> "))
    }
}

#[derive(Debug, Clone)]
pub struct RawHttpResponse {
    pub status: u16,
    pub body: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Clone)]
pub struct LinerApi {
    client: Client,
    direct_client: Client,
    prefer_direct: Arc<AtomicBool>,
    base_url: String,
    session: Arc<RwLock<Option<AuthSession>>>,
    refresh_lock: Arc<Mutex<()>>,
}

impl LinerApi {
    pub fn new(initial_session: Option<AuthSession>) -> Self {
        Self::with_base_url(DEFAULT_API_BASE_URL.to_string(), initial_session)
    }

    pub fn with_base_url(base_url: String, initial_session: Option<AuthSession>) -> Self {
        let mut client_builder = Client::builder()
            .user_agent("vasyan-core/0.1.0")
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15));
        #[cfg(target_os = "windows")]
        {
            client_builder = client_builder.use_native_tls();
        }
        let client = client_builder
            .build()
            .expect("Failed to build HTTP client");

        let mut direct_builder = Client::builder()
            .user_agent("vasyan-core/0.1.0")
            .no_proxy()
            .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15));
        #[cfg(target_os = "windows")]
        {
            direct_builder = direct_builder.use_native_tls();
        }
        let direct_client = direct_builder
            .build()
            .expect("Failed to build direct HTTP client");
        Self {
            client,
            direct_client,
            prefer_direct: Arc::new(AtomicBool::new(false)),
            base_url: base_url.trim().trim_end_matches('/').to_string(),
            session: Arc::new(RwLock::new(initial_session)),
            refresh_lock: Arc::new(Mutex::new(())),
        }
    }

    /// Executes an arbitrary HTTP request through the shared resilient `reqwest` + `rustls`
    /// transport (including automatic direct-IPv4 fallback when a system proxy fails).
    pub async fn execute_raw(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<&str>,
    ) -> Result<RawHttpResponse, String> {
        let http_method = reqwest::Method::from_bytes(method.as_bytes())
            .map_err(|e| format!("Invalid HTTP method '{method}': {e}"))?;
        let res = self
            .send_resilient(|c| {
                let mut req = c.request(http_method.clone(), url);
                for (k, v) in headers {
                    req = req.header(k.as_str(), v.as_str());
                }
                if let Some(b) = body {
                    req = req.body(b.to_string());
                }
                req
            })
            .await
            .map_err(|e| format_net_err("Network error", &e))?;

        let status = res.status().as_u16();
        let resp_headers = res
            .headers()
            .iter()
            .filter_map(|(k, v)| {
                v.to_str()
                    .ok()
                    .map(|val| (k.as_str().to_string(), val.to_string()))
            })
            .collect();
        let resp_body = res
            .text()
            .await
            .map_err(|e| format!("Read response body failed: {e}"))?;

        Ok(RawHttpResponse {
            status,
            body: resp_body,
            headers: resp_headers,
        })
    }

    async fn send_resilient<F>(&self, build: F) -> Result<reqwest::Response, reqwest::Error>
    where
        F: Fn(&Client) -> reqwest::RequestBuilder,
    {
        let use_direct = self.prefer_direct.load(Ordering::Relaxed);
        let (primary, fallback) = if use_direct {
            (&self.direct_client, &self.client)
        } else {
            (&self.client, &self.direct_client)
        };
        match build(primary).send().await {
            Ok(res) => Ok(res),
            Err(primary_err) => match build(fallback).send().await {
                Ok(res) => {
                    self.prefer_direct.store(!use_direct, Ordering::Relaxed);
                    Ok(res)
                }
                Err(_) => Err(primary_err),
            },
        }
    }

    async fn save_session_async(sess: Option<AuthSession>) {
        let _ = tokio::task::spawn_blocking(move || {
            storage::save_session(sess.as_ref());
        })
        .await;
    }

    pub fn http(&self) -> &Client {
        if self.prefer_direct.load(Ordering::Relaxed) {
            &self.direct_client
        } else {
            &self.client
        }
    }

    pub async fn login(&self, email: String, password: String) -> Result<AuthSession, String> {
        let url = format!("{}/v1/auth/login", self.base_url);
        let payload = json!({ "email": email, "password": password });
        let res = self
            .send_resilient(|c| c.post(&url).json(&payload))
            .await
            .map_err(|e| format_net_err("Сетевая ошибка", &e))?;

        if !res.status().is_success() {
            let status = res.status();
            let text = res.text().await.unwrap_or_default();
            return Err(format!("Ошибка входа ({status}): {text}"));
        }

        let sess: AuthSession = res
            .json()
            .await
            .map_err(|e| format!("Ошибка разбора ответа: {e}"))?;
        *self.session.write().await = Some(sess.clone());
        Self::save_session_async(Some(sess.clone())).await;
        Ok(sess)
    }

    pub async fn logout(&self) {
        let token = self
            .session
            .read()
            .await
            .as_ref()
            .map(|s| s.refresh_token.clone());
        if let Some(refresh_token) = token {
            let url = format!("{}/v1/auth/logout", self.base_url);
            let payload = json!({ "refreshToken": refresh_token });
            let _ = self.send_resilient(|c| c.post(&url).json(&payload)).await;
        }
        *self.session.write().await = None;
        Self::save_session_async(None).await;
    }

    async fn refresh_access_token(&self, failed_token: Option<&str>) -> Result<String, String> {
        let _guard = self.refresh_lock.lock().await;

        let refresh_token = {
            let guard = self.session.read().await;
            let Some(sess) = guard.as_ref() else {
                return Err("Нет refresh-токена".to_string());
            };
            // Another concurrent 401 handler already rotated the access token while we waited.
            if failed_token.is_some_and(|ft| !sess.access_token.is_empty() && sess.access_token != ft)
            {
                return Ok(sess.access_token.clone());
            }
            sess.refresh_token.clone()
        };

        let url = format!("{}/v1/auth/refresh", self.base_url);
        let payload = json!({ "refreshToken": refresh_token });
        let res = self
            .send_resilient(|c| c.post(&url).json(&payload))
            .await
            .map_err(|e| format_net_err("Ошибка refresh", &e))?;

        if !res.status().is_success() {
            return Err(format!("Refresh отклонён: {}", res.status()));
        }

        let updated: AuthSession = res
            .json()
            .await
            .map_err(|e| format!("Ошибка парсинга refresh: {e}"))?;
        let token = updated.access_token.clone();
        *self.session.write().await = Some(updated.clone());
        Self::save_session_async(Some(updated)).await;
        Ok(token)
    }

    async fn authed_request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<reqwest::Response, String> {
        let token = self
            .session
            .read()
            .await
            .as_ref()
            .map(|s| s.access_token.clone());

        let url = format!("{}{}", self.base_url, path);
        let build = |c: &Client, tok: Option<&str>| {
            let mut req = c.request(method.clone(), &url);
            if let Some(t) = tok {
                req = req.bearer_auth(t);
            }
            if let Some(b) = body {
                req = req.json(b);
            }
            req
        };

        let mut res = self
            .send_resilient(|c| build(c, token.as_deref()))
            .await
            .map_err(|e| format_net_err("Ошибка сети", &e))?;

        if res.status() == reqwest::StatusCode::UNAUTHORIZED {
            if let Ok(new_tok) = self.refresh_access_token(token.as_deref()).await {
                res = self
                    .send_resilient(|c| build(c, Some(new_tok.as_str())))
                    .await
                    .map_err(|e| format_net_err("Ошибка сети", &e))?;
            }
        }

        if !res.status().is_success() {
            let status = res.status();
            let text = res.text().await.unwrap_or_default();
            return Err(format!("HTTP {status}: {text}"));
        }

        Ok(res)
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let res = self.authed_request(reqwest::Method::GET, path, None).await?;
        res.json::<T>()
            .await
            .map_err(|e| format!("Ошибка JSON ({path}): {e}"))
    }

    pub async fn get_popular(&self) -> Result<Vec<Track>, String> {
        let resp: PopularTracksResponse =
            self.get_json("/v1/explore/popular?window=7d&limit=25").await?;
        Ok(resp.items.into_iter().map(|i| i.track).collect())
    }

    pub async fn get_daily_mixes(&self) -> Result<Vec<DailyMixItem>, String> {
        let resp: DailyMixesResponse = self.get_json("/v1/me/recommendations/daily-mixes").await?;
        Ok(resp.items)
    }

    pub async fn get_my_wave(
        &self,
        vibe: &str,
        exclude_ids: Vec<String>,
    ) -> Result<Vec<Track>, String> {
        let body = json!({
            "vibe": vibe,
            "excludeIds": exclude_ids,
            "limit": 25,
        });
        let res = self
            .authed_request(reqwest::Method::POST, "/v1/me/recommendations/wave", Some(&body))
            .await?;
        let resp: WaveResponse = res
            .json()
            .await
            .map_err(|e| format!("Ошибка JSON (wave): {e}"))?;
        Ok(resp.items)
    }

    pub async fn search_catalog(&self, query: &str) -> Result<SearchBundle, String> {
        let resp: SearchResponse = self
            .get_json(&format!(
                "/v1/catalog/search?q={}&type=all",
                url_encode(query)
            ))
            .await?;
        let mut bundle = SearchBundle::default();
        for item in resp.items {
            match item.item_type.as_str() {
                "artist" => {
                    if let Some(a) = item.into_artist() {
                        bundle.artists.push(a);
                    }
                }
                "album" => {
                    if let Some(al) = item.into_album() {
                        bundle.albums.push(al);
                    }
                }
                "track" => {
                    if let Some(t) = item.into_track() {
                        bundle.tracks.push(t);
                    }
                }
                _ => {}
            }
        }
        Ok(bundle)
    }

    pub async fn search_tracks(&self, query: &str) -> Result<Vec<Track>, String> {
        Ok(self.search_catalog(query).await?.tracks)
    }

    pub async fn get_artist(&self, artist_id: &str) -> Result<ArtistDetails, String> {
        self.get_json(&format!("/v1/catalog/artists/{}", url_encode(artist_id)))
            .await
    }

    pub async fn get_album(&self, album_id: &str) -> Result<AlbumDetails, String> {
        self.get_json(&format!("/v1/catalog/albums/{}", url_encode(album_id)))
            .await
    }

    pub async fn resolve_artist_id(&self, name: &str) -> Result<String, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Пустое имя артиста".to_string());
        }
        let resp: SearchResponse = self
            .get_json(&format!(
                "/v1/catalog/search?q={}&type=artist",
                url_encode(trimmed)
            ))
            .await?;
        let artists: Vec<_> = resp
            .items
            .into_iter()
            .filter_map(|i| i.into_artist())
            .filter(|a| a.id != "unknown")
            .collect();
        let wanted = trimmed.to_lowercase();
        let picked = artists
            .iter()
            .find(|a| a.name.trim().to_lowercase() == wanted)
            .or_else(|| artists.first())
            .cloned()
            .ok_or_else(|| format!("Артист «{trimmed}» не найден"))?;
        Ok(picked.id)
    }

    pub async fn resolve_album_id(&self, title: &str, artist: &str) -> Result<String, String> {
        let query = if artist.trim().is_empty() || artist == "Неизвестный артист" {
            title.trim().to_string()
        } else {
            format!("{} {}", title.trim(), artist.trim())
        };
        if query.is_empty() {
            return Err("Недостаточно данных для поиска альбома".to_string());
        }
        let resp: SearchResponse = self
            .get_json(&format!(
                "/v1/catalog/search?q={}&type=album",
                url_encode(&query)
            ))
            .await?;
        let albums: Vec<_> = resp
            .items
            .into_iter()
            .filter_map(|i| i.into_album())
            .collect();
        let wanted = title.trim().to_lowercase();
        let picked = albums
            .iter()
            .find(|a| a.title.trim().to_lowercase() == wanted)
            .or_else(|| albums.first())
            .cloned()
            .ok_or_else(|| format!("Альбом для «{}» не найден", title.trim()))?;
        Ok(picked.id)
    }

    pub async fn list_liked_tracks(&self) -> Result<Vec<Track>, String> {
        let resp: LikedTracksPage = self.get_json("/v1/me/library/tracks?limit=200").await?;
        Ok(resp.items.into_iter().map(|i| i.track).collect())
    }

    pub async fn list_playlists(&self) -> Result<Vec<UserPlaylist>, String> {
        let resp: PlaylistsResponse = self.get_json("/v1/me/playlists").await?;
        Ok(resp.items)
    }

    pub async fn get_playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Track>, String> {
        let resp: UserPlaylistDetailsResponse = self
            .get_json(&format!("/v1/me/playlists/{}", url_encode(playlist_id)))
            .await?;
        Ok(resp.items.into_iter().map(|i| i.track).collect())
    }

    pub async fn get_playlist_items(
        &self,
        playlist_id: &str,
    ) -> Result<Vec<(String, Track)>, String> {
        let resp: UserPlaylistDetailsResponse = self
            .get_json(&format!("/v1/me/playlists/{}", url_encode(playlist_id)))
            .await?;
        Ok(resp.items.into_iter().map(|i| (i.id, i.track)).collect())
    }

    pub async fn create_playlist(&self, title: &str) -> Result<UserPlaylist, String> {
        let body = json!({ "title": title.trim() });
        let res = self
            .authed_request(reqwest::Method::POST, "/v1/me/playlists", Some(&body))
            .await?;
        res.json::<UserPlaylist>()
            .await
            .map_err(|e| format!("Ошибка разбора ответа: {e}"))
    }

    pub async fn rename_playlist(
        &self,
        playlist_id: &str,
        title: &str,
    ) -> Result<UserPlaylist, String> {
        let body = json!({ "title": title.trim() });
        let res = self
            .authed_request(
                reqwest::Method::PATCH,
                &format!("/v1/me/playlists/{}", url_encode(playlist_id)),
                Some(&body),
            )
            .await?;
        res.json::<UserPlaylist>()
            .await
            .map_err(|e| format!("Ошибка разбора ответа: {e}"))
    }

    pub async fn delete_playlist(&self, playlist_id: &str) -> Result<(), String> {
        self.authed_request(
            reqwest::Method::DELETE,
            &format!("/v1/me/playlists/{}", url_encode(playlist_id)),
            None,
        )
        .await?;
        Ok(())
    }

    pub async fn add_track_to_playlist(
        &self,
        playlist_id: &str,
        track: &Track,
    ) -> Result<String, String> {
        let body = json!({
            "track": track,
            "trackSnapshot": track,
        });
        let res = self
            .authed_request(
                reqwest::Method::POST,
                &format!(
                    "/v1/me/playlists/{}/tracks/{}",
                    url_encode(playlist_id),
                    url_encode(&track.id)
                ),
                Some(&body),
            )
            .await?;
        let item = res
            .json::<PlaylistTrackEntry>()
            .await
            .map_err(|e| format!("Ошибка разбора ответа: {e}"))?;
        Ok(item.id)
    }

    pub async fn remove_playlist_item(
        &self,
        playlist_id: &str,
        item_id: &str,
    ) -> Result<(), String> {
        self.authed_request(
            reqwest::Method::DELETE,
            &format!(
                "/v1/me/playlists/{}/items/{}",
                url_encode(playlist_id),
                url_encode(item_id)
            ),
            None,
        )
        .await?;
        Ok(())
    }

    pub async fn like_track(&self, track: &Track) -> Result<(), String> {
        let body = json!({
            "track": track,
            "trackSnapshot": track,
        });
        self.authed_request(
            reqwest::Method::PUT,
            &format!("/v1/me/library/tracks/{}", url_encode(&track.id)),
            Some(&body),
        )
        .await?;
        Ok(())
    }

    pub async fn unlike_track(&self, track_id: &str) -> Result<(), String> {
        self.authed_request(
            reqwest::Method::DELETE,
            &format!("/v1/me/library/tracks/{}", url_encode(track_id)),
            None,
        )
        .await?;
        Ok(())
    }

    pub async fn fetch_image_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        let res = self
            .send_resilient(|c| c.get(url))
            .await
            .map_err(|e| format_net_err("Ошибка загрузки обложки", &e))?
            .error_for_status()
            .map_err(|e| format!("HTTP ошибка обложки: {e}"))?;
        let bytes = res
            .bytes()
            .await
            .map_err(|e| format!("Ошибка чтения обложки: {e}"))?;
        Ok(bytes.to_vec())
    }

    pub async fn resolve_stream(&self, track: &Track) -> Result<ResolvedRelayStream, String> {
        let path = format!(
            "/v1/stream/resolve?videoId={}&title={}&artist={}&durationMs={}",
            url_encode(&track.id),
            url_encode(&track.title),
            url_encode(&track.artist_names()),
            track.duration_ms
        );
        self.get_json(&path).await
    }

    pub async fn report_track_loudness(&self, track_id: &str, loudness_db: f32) {
        if track_id.is_empty() || !loudness_db.is_finite() {
            return;
        }
        let body = json!({
            "trackId": track_id,
            "loudnessDb": loudness_db.clamp(-24.0, 18.0),
        });
        let _ = self
            .authed_request(reqwest::Method::POST, "/v1/stream/loudness", Some(&body))
            .await;
    }

    pub async fn search_lyrics(&self, track: &Track) -> Result<Vec<LyricLine>, String> {
        let artist = track.artist_names();
        let path = format!(
            "/v1/me/lyrics/search?title={}&artist={}&durationMs={}",
            url_encode(&track.title),
            url_encode(&artist),
            track.duration_ms
        );
        let resp: LyricsSearchResponse = self.get_json(&path).await?;
        match resp.candidate {
            Some(c) => {
                let lines = parse_lyrics_lines(&c.lyrics.format, &c.lyrics.content);
                if lines.is_empty() {
                    Err("Текст песни не найден".to_string())
                } else {
                    Ok(lines)
                }
            }
            None => Err("Текст песни не найден".to_string()),
        }
    }
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", byte));
            }
        }
    }
    out
}
