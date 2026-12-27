mod auth;

use crate::models::{
    parse_lyrics_lines, AlbumDetails, ArtistDetails, AuthSession, DailyMixItem, DailyMixesResponse,
    LikedTracksPage, LyricLine, LyricsSearchResponse, PlaylistTrackEntry, PlaylistsResponse,
    PopularTracksResponse, ResolvedRelayStream, SearchBundle, SearchResponse, Track, UserPlaylist,
    UserPlaylistDetailsResponse, WaveResponse,
};
use crate::storage;
use crate::recording::{check_duration, durations_match, normalize_name};
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::error::Error as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, RwLock};

pub const DEFAULT_API_BASE_URL: &str = "https://vasyan-worker.vasyan.workers.dev";
pub const RAILWAY_API_BASE_URL: &str = "https://vasyan-worker-production.up.railway.app";
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HTTP_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetErrorKind {
    Dns,
    Tls,
    Timeout,
    Proxy,
    Offline,
}

#[derive(Debug, Clone)]
pub struct NetworkCheckResult {
    pub name: String,
    pub ok: bool,
    pub latency_ms: u64,
    pub detail: String,
}

fn collect_err_chain(err: &reqwest::Error) -> String {
    let mut parts = vec![err.to_string()];
    let mut src = err.source();
    while let Some(s) = src {
        parts.push(s.to_string());
        src = s.source();
    }
    parts.join(" -> ")
}

pub fn classify_error_text(is_timeout: bool, text: &str) -> NetErrorKind {
    let lower = text.to_ascii_lowercase();
    if is_timeout || lower.contains("timed out") || lower.contains("timeout") {
        return NetErrorKind::Timeout;
    }
    if lower.contains("dns")
        || lower.contains("os error 11001")
        || lower.contains("failed to lookup")
        || lower.contains("unknown host")
        || lower.contains("no such host")
        || lower.contains("name or service not known")
        || lower.contains("неизвестен")
    {
        return NetErrorKind::Dns;
    }
    if lower.contains("tunnel")
        || lower.contains("proxy")
        || lower.contains("os error 10061")
        || lower.contains("connection refused")
        || lower.contains("отверг запрос на подключение")
    {
        return NetErrorKind::Proxy;
    }
    if lower.contains("tls")
        || lower.contains("ssl")
        || lower.contains("handshake")
        || lower.contains("certificate")
        || lower.contains("schannel")
        || lower.contains("os error 10054")
        || lower.contains("connection reset")
        || lower.contains("принудительно разорвал")
    {
        return NetErrorKind::Tls;
    }
    NetErrorKind::Offline
}

pub fn classify_reqwest_error(err: &reqwest::Error) -> NetErrorKind {
    classify_error_text(err.is_timeout(), &collect_err_chain(err))
}

pub fn friendly_network_error(err: &reqwest::Error) -> String {
    match classify_reqwest_error(err) {
        NetErrorKind::Dns => {
            "Ошибка DNS: не удалось найти сервер Vasyan. Проверьте интернет или включите безопасный DNS."
                .into()
        }
        NetErrorKind::Tls => {
            "Сбой защищённого соединения (TLS/DPI). Проверьте системное время, VPN или обход блокировок."
                .into()
        }
        NetErrorKind::Timeout => {
            "Превышено время ожидания ответа от Vasyan. Проверьте соединение и попробуйте ещё раз."
                .into()
        }
        NetErrorKind::Proxy => {
            "Локальный прокси/VPN недоступен или отклонил подключение. Проверьте VPN или отключите прокси."
                .into()
        }
        NetErrorKind::Offline => {
            "Нет подключения к серверу Vasyan. Проверьте интернет и повторите попытку.".into()
        }
    }
}

pub fn friendly_register_network_error(err: &reqwest::Error) -> String {
    let cause = match classify_reqwest_error(err) {
        NetErrorKind::Dns => "Ошибка DNS при обращении к серверу.",
        NetErrorKind::Tls => "Сбой защищённого соединения (TLS/DPI).",
        NetErrorKind::Timeout => "Сервер не ответил вовремя после отправки регистрации.",
        NetErrorKind::Proxy => "Системный прокси/VPN оборвал соединение.",
        NetErrorKind::Offline => "Связь с сервером прервалась.",
    };
    format!(
        "{cause} Если аккаунт уже успел создаться, нажмите «Попробовать войти» — повторно регистрироваться не нужно."
    )
}

fn format_net_err(prefix: &str, err: &reqwest::Error) -> String {
    format!("{prefix}: {:?}", classify_reqwest_error(err))
}

#[derive(Debug, Clone)]
pub struct RawHttpResponse {
    pub status: u16,
    pub body: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Clone)]
pub struct VasyanApi {
    playback_snapshots: Arc<tokio::sync::OnceCell<bool>>,
    client: Client,
    base_url: Arc<std::sync::RwLock<String>>,
    server_proxy_all: Arc<AtomicBool>,
    session: Arc<RwLock<Option<AuthSession>>>,
    refresh_lock: Arc<Mutex<()>>,
}

impl VasyanApi {
    pub fn resolve_default_base_url() -> String {
        if let Ok(raw) = std::env::var("VASYAN_API_BASE_URL") {
            let trimmed = raw.trim().trim_end_matches('/');
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Some(raw) = option_env!("VASYAN_API_BASE_URL") {
            let trimmed = raw.trim().trim_end_matches('/');
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        DEFAULT_API_BASE_URL.to_string()
    }

    pub fn resolve_default_server_proxy_all() -> bool {
        fn parse_flag(raw: &str) -> Option<bool> {
            match raw.trim().to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => Some(true),
                "0" | "false" | "no" | "off" => Some(false),
                _ => None,
            }
        }
        if let Ok(raw) = std::env::var("VASYAN_SERVER_PROXY_ALL") {
            if let Some(val) = parse_flag(&raw) {
                return val;
            }
        }
        if let Some(raw) = option_env!("VASYAN_SERVER_PROXY_ALL") {
            if let Some(val) = parse_flag(raw) {
                return val;
            }
        }
        false
    }

    pub fn from_settings(use_railway_server: bool, initial_session: Option<AuthSession>) -> Self {
        if use_railway_server {
            let api = Self::with_base_url(RAILWAY_API_BASE_URL.to_string(), initial_session);
            api.set_server_proxy_all(true);
            api
        } else {
            Self::new(initial_session)
        }
    }

    pub fn base_url(&self) -> String {
        self.base_url
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| DEFAULT_API_BASE_URL.to_string())
    }

    pub fn set_base_url(&self, base_url: &str) {
        let normalized = base_url.trim().trim_end_matches('/').to_string();
        if let Ok(mut guard) = self.base_url.write() {
            *guard = normalized;
        }
    }

    pub fn is_server_proxy_all(&self) -> bool {
        self.server_proxy_all.load(Ordering::Relaxed)
    }

    pub fn set_server_proxy_all(&self, enabled: bool) {
        self.server_proxy_all.store(enabled, Ordering::Relaxed);
    }

    pub fn set_railway_mode(&self, enabled: bool) {
        if enabled {
            self.set_base_url(RAILWAY_API_BASE_URL);
            self.set_server_proxy_all(true);
        } else {
            self.set_base_url(&Self::resolve_default_base_url());
            self.set_server_proxy_all(Self::resolve_default_server_proxy_all());
        }
    }

    pub fn proxy_cover_url(&self, raw_url: &str) -> String {
        let base = self.base_url();
        if !raw_url.starts_with("https://") || raw_url.starts_with(&base) {
            return raw_url.to_string();
        }
        format!("{base}/v1/cover?u={}", url_encode(raw_url))
    }

    pub fn new(initial_session: Option<AuthSession>) -> Self {
        Self::with_base_url(Self::resolve_default_base_url(), initial_session)
    }

    pub fn with_base_url(base_url: String, initial_session: Option<AuthSession>) -> Self {
        #[allow(unused_mut)]
        let mut client_builder = Client::builder()
            .user_agent("vasyan-core/0.1.0")
            .connect_timeout(HTTP_CONNECT_TIMEOUT)
            .timeout(HTTP_REQUEST_TIMEOUT)
            .tcp_keepalive(Duration::from_secs(30));
        #[cfg(target_os = "windows")]
        {
            client_builder = client_builder.use_native_tls();
        }
        let client = client_builder
            .build()
            .expect("Failed to build HTTP client");

        Self {
            client,
            base_url: Arc::new(std::sync::RwLock::new(
                base_url.trim().trim_end_matches('/').to_string(),
            )),
            server_proxy_all: Arc::new(AtomicBool::new(Self::resolve_default_server_proxy_all())),
            playback_snapshots: Default::default(),
            session: Arc::new(RwLock::new(initial_session)),
            refresh_lock: Arc::new(Mutex::new(())),
        }
    }

    /// Uses the same system proxy policy as playback.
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
        // A transient failure must never change the route of subsequent media requests.
        match build(&self.client).send().await {
            Ok(response) => Ok(response),
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(350)).await;
                build(&self.client).send().await
            }
        }
    }

    async fn save_session_async(sess: Option<AuthSession>) {
        let _ = tokio::task::spawn_blocking(move || {
            storage::save_session(sess.as_ref());
        })
        .await;
    }

    pub fn http(&self) -> &Client {
        &self.client
    }

    pub async fn logout(&self) {
        let token = self.session.write().await.take().map(|s| s.refresh_token);
        Self::save_session_async(None).await;
        if let Some(refresh_token) = token {
            let url = format!("{}/v1/auth/logout", self.base_url());
            let payload = json!({ "refreshToken": refresh_token });
            let _ = self.send_resilient(|c| c.post(&url).json(&payload)).await;
        }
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

        let url = format!("{}/v1/auth/refresh", self.base_url());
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
        let res = self.send_authenticated(method, path, body).await?;
        if !res.status().is_success() {
            let status = res.status();
            let text = res.text().await.unwrap_or_default();
            return Err(format!("HTTP {status}: {text}"));
        }
        Ok(res)
    }

    async fn send_authenticated(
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

        let url = format!("{}{}", self.base_url(), path);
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
            self.get_json("/v1/explore/popular?window=24h&limit=30").await?;
        Ok(resp.items.into_iter().map(|i| i.track).collect())
    }

    pub async fn get_daily_mixes(&self) -> Result<Vec<DailyMixItem>, String> {
        let resp: DailyMixesResponse = self.get_json("/v1/me/recommendations/daily-mixes").await?;
        Ok(resp.items)
    }

    pub async fn report_playback(&self, event: &crate::listening::PlaybackEvent) -> Result<(), String> {
        // Older workers insert a separate history row for every POST.
        if !event.final_snapshot {
            let supported = self.playback_snapshots.get_or_init(|| async {
                let Ok(response) = self.client.get(format!("{}/health", self.base_url()))
                    .timeout(Duration::from_secs(4)).send().await else { return false };
                match response.json::<serde_json::Value>().await {
                    Ok(info) => info["playbackSnapshots"] == true,
                    Err(_) => false,
                }
            }).await;
            if !*supported {
                return Ok(());
            }
        }
        let body = serde_json::to_value(event).map_err(|e| e.to_string())?;
        self.authed_request(reqwest::Method::POST, "/v1/me/playback/events", Some(&body)).await?;
        Ok(())
    }

    pub async fn get_my_wave(
        &self,
        vibe: &str,
        exclude_ids: Vec<String>,
        exploration: f32,
    ) -> Result<Vec<Track>, String> {
        let body = json!({
            "vibe": vibe,
            "excludeIds": exclude_ids,
            "exploration": exploration,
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
            .await
            .map_err(|err| {
                if let Some((_, json_part)) = err.split_once(": ") {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_part) {
                        if let Some(msg) = val
                            .get("error")
                            .and_then(|e| e.get("message"))
                            .or_else(|| val.get("message"))
                            .and_then(|m| m.as_str())
                        {
                            return msg.to_string();
                        }
                    }
                }
                err
            })?;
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
        // Older servers only include SoundCloud tracks in mixed search.
        let wanted = query.trim().to_lowercase();
        for track in &bundle.tracks {
            for artist in &track.artists {
                let Some(id) = artist.id.as_ref().filter(|id| id.starts_with("sc:user:")) else { continue };
                if artist.name.trim().to_lowercase() == wanted && !bundle.artists.iter().any(|a| a.id == *id) {
                    bundle.artists.push(crate::models::ArtistSearchHit {
                        id: id.clone(), name: artist.name.clone(), cover: track.cover.clone(),
                    });
                }
            }
        }
        Ok(bundle)
    }

    pub async fn search_tracks(&self, query: &str) -> Result<Vec<Track>, String> {
        Ok(self.search_catalog(query).await?.tracks)
    }

    pub(crate) async fn search_youtube_recordings(&self, query: &str) -> Result<Vec<Track>, String> {
        let response: SearchResponse = self
            .get_json(&format!(
                "/v1/catalog/search?q={}&type=track&source=youtube",
                url_encode(query)
            ))
            .await?;
        // The Worker filters known clips and returns alternative song IDs before catalog deduplication.
        Ok(response
            .items
            .into_iter()
            .filter(|item| item.audio_variant.as_deref() != Some("youtube-video"))
            .filter_map(|item| item.into_track())
            .collect())
    }

    pub async fn get_artist(&self, artist_id: &str) -> Result<ArtistDetails, String> {
        self.get_json(&format!("/v1/catalog/artists/{}", url_encode(artist_id)))
            .await
    }

    /// Compatibility with servers that still send sc:user IDs to YouTube Music.
    pub async fn soundcloud_artist_tracks(&self, id: &str, name: &str) -> Result<Vec<Track>, String> {
        let response: SearchResponse = self.get_json(&format!(
            "/v1/catalog/search?q={}&type=track&source=soundcloud", url_encode(name)
        )).await?;
        Ok(response.items.into_iter().filter_map(|item| item.into_track())
            .filter(|track| track.id.starts_with("sc:") &&
                track.artists.iter().any(|a| a.id.as_deref() == Some(id)))
            .collect())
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

    pub async fn resolve_album_id_for_track(&self, track: &Track) -> Result<String, String> {
        if let Some(alb) = &track.album {
            let id = alb.id.trim();
            if !id.is_empty() && id != "unknown" {
                return Ok(id.to_string());
            }
        }
        // 1. For native YouTube tracks, ask the catalog track details endpoint for the canonical album ID.
        if track.id.len() == 11 && !track.id.starts_with("sp:") && !track.id.starts_with("sc:") {
            if let Ok(details) = self
                .get_json::<crate::models::Track>(&format!(
                    "/v1/catalog/tracks/{}",
                    url_encode(&track.id)
                ))
                .await
            {
                if let Some(alb) = details.album {
                    let id = alb.id.trim();
                    if !id.is_empty() && id != "unknown" {
                        return Ok(id.to_string());
                    }
                }
            }
        }
        // 2. Fall back to album search using album title (when known) and requiring artist match.
        let search_title = track
            .album
            .as_ref()
            .map(|a| a.title.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| track.title.trim());
        let artist = track.artist_names();
        self.resolve_album_id(search_title, &artist).await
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
        pick_matching_album_id(&albums, title, artist)
            .ok_or_else(|| format!("Альбом для «{}» не найден", title.trim()))
    }

    pub async fn list_liked_tracks(&self) -> Result<Vec<Track>, String> {
        let mut tracks = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut cursors = std::collections::HashSet::new();
        let base = "/v1/me/library/tracks?limit=200";
        let mut path = base.to_owned();
        loop {
            let page: LikedTracksPage = self.get_json(&path).await?;
            tracks.extend(page.items.into_iter().map(|i| i.track).filter(|t| seen.insert(t.id.clone())));
            let Some(next) = page.next_cursor.filter(|c| !c.is_empty()) else { return Ok(tracks) };
            if !cursors.insert(next.clone()) { return Err("Повтор страницы избранного".into()); }
            path = format!("{base}&cursor={}", url_encode(&next));
        }
    }

    pub async fn listening_history(&self, cursor: Option<&str>) -> Result<(Vec<Track>, Option<String>), String> {
        let mut path = "/v1/me/history?limit=100".to_owned();
        if let Some(value) = cursor { path.push_str(&format!("&cursor={}", url_encode(value))); }
        let page: LikedTracksPage = self.get_json(&path).await?;
        Ok((page.items.into_iter().map(|i| i.track).collect(), page.next_cursor))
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
        let target = if self.is_server_proxy_all() {
            self.proxy_cover_url(url)
        } else {
            url.to_string()
        };
        let res = self
            .send_resilient(|c| c.get(&target))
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
        if track.id.get(..3).is_some_and(|prefix| prefix.eq_ignore_ascii_case("sc:")) {
            let stream = self.resolve_soundcloud_id(&track.id.to_ascii_lowercase()).await?;
            Self::validate_relay_recording(track, &stream)?;
            return Ok(stream);
        }
        // For a YouTube original, try an exact catalog match first so official SoundCloud uploads
        // remain preferred. If that misses, fall through to `/v1/stream/resolve`, which handles
        // "Artist - Title", label uploads, and benign tags while validating the pinned recording.
        let mut tried_catalog = false;
        if crate::innertube::normalize_video_id(&track.id).is_ok() {
            tried_catalog = true;
            match self.resolve_catalog_soundcloud_match(track).await {
                Ok(stream) => return Ok(stream),
                Err(err) => {
                    crate::logger::log(
                        "relay",
                        format!(
                            "Catalog SC exact match missed for {}: {err}; falling back to /v1/stream/resolve",
                            track.id
                        ),
                    );
                }
            }
        }
        let primary_artist = track
            .artists
            .first()
            .map_or("", |artist| artist.name.as_str());
        let path = format!(
            "/v1/stream/resolve?videoId={}&title={}&artist={}&durationMs={}&primaryArtist={}",
            url_encode(&track.id),
            url_encode(&track.title),
            url_encode(&track.artist_names()),
            track.duration_ms,
            url_encode(primary_artist)
        );
        let res = self.send_authenticated(reqwest::Method::GET, &path, None).await?;
        if !res.status().is_success() {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            let relay_error = format!("HTTP {status}: {body}");
            if !tried_catalog
                && status == reqwest::StatusCode::BAD_GATEWAY
                && is_legacy_soundcloud_search_miss(&body)
            {
                return self
                    .resolve_catalog_soundcloud_match(track)
                    .await
                    .map_err(|error| format!("{relay_error} ({error})"));
            }
            return Err(relay_error);
        }

        let stream: ResolvedRelayStream = res
            .json()
            .await
            .map_err(|e| format!("Ошибка JSON ({path}): {e}"))?;
        if stream.recording_id.is_none() {
            if !tried_catalog {
                return self.resolve_catalog_soundcloud_match(track).await;
            }
            return Err("SoundCloud не подтвердил соответствие записи".to_string());
        }
        Self::validate_relay_recording(track, &stream)?;
        Ok(stream)
    }

    async fn resolve_soundcloud_id(&self, id: &str) -> Result<ResolvedRelayStream, String> {
        if !is_soundcloud_id(id) {
            return Err("Некорректный ID SoundCloud".to_string());
        }
        let mut stream: ResolvedRelayStream = self
            .get_json(&format!("/v1/stream/resolve?videoId={}", url_encode(id)))
            .await?;
        confirm_exact_soundcloud_id(&mut stream, id)?;
        Ok(stream)
    }

    async fn resolve_catalog_soundcloud_match(&self, reference: &Track) -> Result<ResolvedRelayStream, String> {
        if reference.duration_ms == 0 || reference.artists.is_empty() || reference.title.trim().is_empty() {
            return Err("Не хватает метаданных для поиска записи SoundCloud".to_string());
        }
        let query = format!("{} {}", reference.artist_names(), reference.title);
        let response: SearchResponse = self
            .get_json(&format!(
                "/v1/catalog/search?q={}&type=track&source=soundcloud",
                url_encode(&query)
            ))
            .await?;
        let candidates = response.items.into_iter().filter_map(|item| item.into_track());
        for candidate in catalog_soundcloud_matches(reference, candidates).into_iter().take(3) {
            let Ok(mut stream) = self.resolve_soundcloud_id(&candidate.id).await else {
                continue;
            };
            if stream.duration_ms == 0 {
                stream.duration_ms = candidate.duration_ms;
            }
            if Self::validate_relay_recording(reference, &stream).is_ok() {
                return Ok(stream);
            }
        }
        Err("Подходящая запись на SoundCloud недоступна".to_string())
    }

    fn validate_relay_recording(track: &Track, stream: &ResolvedRelayStream) -> Result<(), String> {
        let unverified = "SoundCloud не подтвердил соответствие записи";
        let recording_id = stream.recording_id.as_deref().ok_or(unverified)?;
        if stream.source != "soundcloud" || !is_soundcloud_id(recording_id) {
            return Err(unverified.to_string());
        }
        let play_url = reqwest::Url::parse(&stream.url).map_err(|_| unverified)?;
        let pinned = play_url.query_pairs().find(|(key, _)| key == "videoId");
        if !pinned.is_some_and(|(_, id)| id == recording_id) {
            return Err(unverified.to_string());
        }
        if track.id.to_ascii_lowercase().starts_with("sc:") {
            if !track.id.eq_ignore_ascii_case(recording_id) {
                return Err(unverified.to_string());
            }
        } else if !durations_match(track.duration_ms, stream.duration_ms) {
            return Err(unverified.to_string());
        }
        check_duration(track.duration_ms, stream.duration_ms)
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

    /// Runs privacy-safe connectivity diagnostics (zero passwords, tokens, or personal data).
    pub async fn run_network_diagnostics(&self) -> Vec<NetworkCheckResult> {
        let base_url = self.base_url();
        let host = base_url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or("vasyan-worker.vasyan.workers.dev")
            .split(':')
            .next()
            .unwrap_or("vasyan-worker.vasyan.workers.dev")
            .to_string();

        let dns_fut = {
            let host = host.clone();
            async move {
                let t0 = Instant::now();
                let res = tokio::time::timeout(
                    Duration::from_secs(6),
                    tokio::net::lookup_host((host.as_str(), 443)),
                )
                .await;
                let ms = t0.elapsed().as_millis() as u64;
                match res {
                    Ok(Ok(addrs)) => {
                        let count = addrs.count();
                        if count > 0 {
                            NetworkCheckResult {
                                name: "DNS сервера Vasyan".into(),
                                ok: true,
                                latency_ms: ms,
                                detail: format!("Доступен ({count} IP)"),
                            }
                        } else {
                            NetworkCheckResult {
                                name: "DNS сервера Vasyan".into(),
                                ok: false,
                                latency_ms: ms,
                                detail: "Не вернулись IP-адреса".into(),
                            }
                        }
                    }
                    Ok(Err(_)) => NetworkCheckResult {
                        name: "DNS сервера Vasyan".into(),
                        ok: false,
                        latency_ms: ms,
                        detail: "Ошибка DNS (хост не найден)".into(),
                    },
                    Err(_) => NetworkCheckResult {
                        name: "DNS сервера Vasyan".into(),
                        ok: false,
                        latency_ms: ms,
                        detail: "Таймаут DNS".into(),
                    },
                }
            }
        };

        let api_fut = {
            let api = self.clone();
            async move {
                let t0 = Instant::now();
                let url = format!("{}/v1/explore/popular?window=7d&limit=1", api.base_url());
                let res = api.send_resilient(|c| c.get(&url)).await;
                let ms = t0.elapsed().as_millis() as u64;
                match res {
                    Ok(r) if r.status().is_success() => NetworkCheckResult {
                        name: "Сервер Vasyan (API)".into(),
                        ok: true,
                        latency_ms: ms,
                        detail: format!("HTTP {}", r.status().as_u16()),
                    },
                    Ok(r) => NetworkCheckResult {
                        name: "Сервер Vasyan (API)".into(),
                        ok: false,
                        latency_ms: ms,
                        detail: format!("Сервис вернул HTTP {}", r.status().as_u16()),
                    },
                    Err(e) => NetworkCheckResult {
                        name: "Сервер Vasyan (API)".into(),
                        ok: false,
                        latency_ms: ms,
                        detail: match classify_reqwest_error(&e) {
                            NetErrorKind::Dns => "Ошибка DNS".into(),
                            NetErrorKind::Tls => "Сбой TLS / DPI".into(),
                            NetErrorKind::Timeout => "Таймаут подключения".into(),
                            NetErrorKind::Proxy => "Прокси/VPN недоступен".into(),
                            NetErrorKind::Offline => "Нет связи".into(),
                        },
                    },
                }
            }
        };

        let yt_fut = {
            let client = self.http().clone();
            async move {
                let t0 = Instant::now();
                let res = client
                    .get("https://www.youtube.com/generate_204")
                    .timeout(Duration::from_secs(8))
                    .send()
                    .await;
                let ms = t0.elapsed().as_millis() as u64;
                match res {
                    Ok(r) if r.status().is_success() || r.status().as_u16() == 204 => {
                        NetworkCheckResult {
                            name: "YouTube (прямой аудиопоток)".into(),
                            ok: true,
                            latency_ms: ms,
                            detail: format!("Доступен (HTTP {})", r.status().as_u16()),
                        }
                    }
                    Ok(r) => NetworkCheckResult {
                        name: "YouTube (прямой аудиопоток)".into(),
                        ok: false,
                        latency_ms: ms,
                        detail: format!("HTTP {}", r.status().as_u16()),
                    },
                    Err(e) => NetworkCheckResult {
                        name: "YouTube (прямой аудиопоток)".into(),
                        ok: false,
                        latency_ms: ms,
                        detail: match classify_reqwest_error(&e) {
                            NetErrorKind::Dns => "Ошибка DNS".into(),
                            NetErrorKind::Tls => "Блокировка TLS / DPI".into(),
                            NetErrorKind::Timeout => "Таймаут (требуется VPN или zapret)".into(),
                            NetErrorKind::Proxy => "Прокси/VPN недоступен".into(),
                            NetErrorKind::Offline => "Нет связи".into(),
                        },
                    },
                }
            }
        };

        let sc_fut = {
            let api = self.clone();
            async move {
                let t0 = Instant::now();
                let url = format!(
                    "{}/v1/stream/resolve?videoId=dQw4w9WgXcQ&title=Never+Gonna+Give+You+Up&artist=Rick+Astley",
                    api.base_url()
                );
                let res = api.send_resilient(|c| c.get(&url)).await;
                let ms = t0.elapsed().as_millis() as u64;
                match res {
                    Ok(r) if r.status().is_success() => NetworkCheckResult {
                        name: "SoundCloud (релей-поток)".into(),
                        ok: true,
                        latency_ms: ms,
                        detail: "Поток доступен".into(),
                    },
                    Ok(r) => NetworkCheckResult {
                        name: "SoundCloud (релей-поток)".into(),
                        ok: false,
                        latency_ms: ms,
                        detail: format!("Релей вернул HTTP {}", r.status().as_u16()),
                    },
                    Err(e) => NetworkCheckResult {
                        name: "SoundCloud (релей-поток)".into(),
                        ok: false,
                        latency_ms: ms,
                        detail: match classify_reqwest_error(&e) {
                            NetErrorKind::Dns => "Ошибка DNS".into(),
                            NetErrorKind::Tls => "Сбой TLS / DPI".into(),
                            NetErrorKind::Timeout => "Таймаут ответа".into(),
                            NetErrorKind::Proxy => "Прокси/VPN недоступен".into(),
                            NetErrorKind::Offline => "Нет связи".into(),
                        },
                    },
                }
            }
        };

        let (dns, api_r, yt, sc) = tokio::join!(dns_fut, api_fut, yt_fut, sc_fut);
        vec![dns, api_r, yt, sc]
    }
}

fn is_soundcloud_id(id: &str) -> bool {
    id.strip_prefix("sc:").is_some_and(|digits| {
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn confirm_exact_soundcloud_id(stream: &mut ResolvedRelayStream, id: &str) -> Result<(), String> {
    // Called only for a resolve request containing the explicit ID and no search text.
    let invalid = "Релей не подтвердил точный ID SoundCloud";
    let url = reqwest::Url::parse(&stream.url).map_err(|_| invalid)?;
    let mut params = url.query_pairs();
    let pinned = params.next().is_some_and(|(key, value)| key == "videoId" && value == id)
        && params.next().is_none();
    let expected_path = if stream.is_hls { "/v1/stream/play.m3u8" } else { "/v1/stream/play" };
    if stream.source != "soundcloud"
        || !pinned
        || url.path() != expected_path
        || stream.recording_id.as_deref().is_some_and(|reported| reported != id)
    {
        return Err(invalid.to_string());
    }
    stream.recording_id = Some(id.to_string());
    Ok(())
}

fn is_legacy_soundcloud_search_miss(body: &str) -> bool {
    let Ok(payload) = serde_json::from_str::<serde_json::Value>(body) else {
        return false;
    };
    payload["code"] == "STREAM_UNAVAILABLE"
        && payload["message"].as_str().is_some_and(|message| {
            message.contains("(sc:0-results)") || message.contains("(sc:no-playable-in-")
        })
}

fn catalog_soundcloud_matches(reference: &Track, candidates: impl Iterator<Item = Track>) -> Vec<Track> {
    let title = normalize_name(&reference.title);
    let Some(artist) = reference.artists.first().map(|artist| normalize_name(&artist.name)) else {
        return Vec::new();
    };
    if title.is_empty() || artist.is_empty() {
        return Vec::new();
    }
    let mut matches: Vec<_> = candidates
        .filter(|candidate| {
            is_soundcloud_id(&candidate.id)
                && durations_match(reference.duration_ms, candidate.duration_ms)
                && normalize_name(&candidate.title) == title
                && candidate.artists.first().is_some_and(|a| normalize_name(&a.name) == artist)
        })
        .collect();
    matches.sort_by_key(|candidate| reference.duration_ms.abs_diff(candidate.duration_ms));
    matches
}

#[cfg(test)]
mod net_tests {
    use super::*;

    #[tokio::test]
    async fn failed_proxy_never_retries_directly_or_changes_the_media_client() {
        // A direct fallback would connect to the listening origin instead of failing.
        let origin = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", origin.local_addr().unwrap());
        let mut api = VasyanApi::with_base_url(url.clone(), None);
        api.client = Client::builder()
            .proxy(reqwest::Proxy::all(format!("http://{}", proxy.local_addr().unwrap())).unwrap())
            .timeout(Duration::from_secs(1))
            .build().unwrap();
        drop(proxy);
        assert!(api.send_resilient(|c| c.get(&url)).await.is_err());
        assert!(api.http().get(&url).send().await.is_err());
        origin.set_nonblocking(true).unwrap();
        assert_eq!(origin.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    }

    #[tokio::test]
    async fn youtube_fallback_skips_a_same_length_remix_and_pins_the_original() {
        check_catalog_fallback("albumTrack1", false).await;
    }

    #[tokio::test]
    async fn youtube_fallback_uses_worker_edge_match_when_catalog_exact_match_misses() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let mut api = VasyanApi::with_base_url(base_url.clone(), None);
        api.client = Client::builder().no_proxy().build().unwrap();
        let responses = [
            ("/v1/catalog/search?", "200 OK", json!({ "items": [] })),
            (
                "/v1/stream/resolve?videoId=albumTrack1&",
                "200 OK",
                json!({
                    "url": format!("{base_url}/v1/stream/play.m3u8?videoId=sc%3A22"),
                    "source": "soundcloud",
                    "isHls": true,
                    "recordingId": "sc:22",
                    "durationMs": 165_000
                }),
            ),
        ];
        let server = std::thread::spawn(move || {
            for (path, status, body) in responses {
                let (mut client, _) = listener.accept().unwrap();
                client.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let mut reader = BufReader::new(&client);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with(&format!("GET {path}")), "{line}");
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let body = body.to_string();
                write!(client, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let reference: Track = serde_json::from_value(json!({
            "id": "albumTrack1", "title": "Song", "durationMs": 165_000,
            "artists": [{ "name": "Artist" }]
        }))
        .unwrap();
        let stream = tokio::time::timeout(Duration::from_secs(5), api.resolve_stream(&reference))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stream.recording_id.as_deref(), Some("sc:22"));
        assert_eq!(stream.duration_ms, 165_000);
        server.join().unwrap();
    }

    #[tokio::test]
    async fn legacy_worker_502_retries_with_a_verified_catalog_id() {
        check_catalog_fallback("sp:albumTrack1", true).await;
    }

    async fn check_catalog_fallback(track_id: &str, legacy: bool) {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let mut api = VasyanApi::with_base_url(base_url.clone(), None);
        api.client = Client::builder().no_proxy().build().unwrap();
        let responses = [
            ("/v1/stream/resolve?videoId=sp%3AalbumTrack1&", "502 Bad Gateway", json!({
                "code": "STREAM_UNAVAILABLE",
                "message": "Unable to resolve relay stream (sc:no-playable-in-15)."
            })),
            ("/v1/catalog/search?", "200 OK", json!({ "items": [
                { "type": "track", "id": "sc:10", "title": "Song (Remix)", "artists": [{ "name": "Artist" }], "durationMs": 165_000 },
                { "type": "track", "id": "sc:11", "title": "Song", "artists": [{ "name": "Artist" }], "durationMs": 165_000 }
            ] })),
            ("/v1/stream/resolve?videoId=sc%3A11 ", "200 OK", json!({
                "url": format!("{base_url}/v1/stream/play.m3u8?videoId=sc%3A11"),
                "source": "soundcloud",
                "isHls": true
            })),
        ];
        let server = std::thread::spawn(move || {
            for (path, status, body) in responses.into_iter().skip(usize::from(!legacy)) {
                let (mut client, _) = listener.accept().unwrap();
                client.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let mut reader = BufReader::new(&client);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with(&format!("GET {path}")), "{line}");
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let body = body.to_string();
                write!(client, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let reference: Track = serde_json::from_value(json!({
            "id": track_id, "title": "Song", "durationMs": 165_000,
            "artists": [{ "name": "Artist" }]
        })).unwrap();
        let stream = tokio::time::timeout(Duration::from_secs(5), api.resolve_stream(&reference))
            .await.unwrap().unwrap();
        assert_eq!(stream.recording_id.as_deref(), Some("sc:11"));
        assert_eq!(stream.duration_ms, 165_000);
        server.join().unwrap();
    }

    #[test]
    fn modern_worker_rejection_does_not_repeat_soundcloud_search() {
        assert!(!is_legacy_soundcloud_search_miss(
            r#"{"code":"STREAM_UNAVAILABLE","message":"Unable to resolve relay stream (sc:matching-recording-unavailable)."}"#,
        ));
        assert!(!is_legacy_soundcloud_search_miss("Bad Gateway"));
    }

    #[test]
    fn relay_plays_only_a_pinned_and_verified_recording() {
        let mut track: Track = serde_json::from_value(json!({
            "id": "CjnFzPhM72I", "title": "flash", "durationMs": 165_000
        }))
        .unwrap();
        let mut stream: ResolvedRelayStream = serde_json::from_value(json!({
            "url": "https://worker.test/v1/stream/play.m3u8?videoId=CjnFzPhM72I&title=flash",
            "source": "soundcloud", "isHls": true
        }))
        .unwrap();
        assert!(VasyanApi::validate_relay_recording(&track, &stream).is_err());
        stream.recording_id = Some("sc:123".to_string());
        stream.duration_ms = 166_000;
        assert!(VasyanApi::validate_relay_recording(&track, &stream).is_err());
        stream.url = "https://worker.test/v1/stream/play.m3u8?videoId=sc%3A123".to_string();
        assert!(VasyanApi::validate_relay_recording(&track, &stream).is_ok());
        stream.duration_ms = 234_000;
        assert!(VasyanApi::validate_relay_recording(&track, &stream).is_err());
        stream.duration_ms = 165_000;
        track.id = "sc:999".to_string();
        assert!(VasyanApi::validate_relay_recording(&track, &stream).is_err());
    }

    #[test]
    fn legacy_relay_only_opens_a_matching_catalog_entry_by_id() {
        let reference: Track = serde_json::from_value(json!({
            "id": "CjnFzPhM72I", "title": "flash", "durationMs": 165_000,
            "artists": [{ "name": "2hollis" }]
        })).unwrap();
        let candidates = [
            ("sc:1", "heart attack", "2hollis", 165_000),
            ("sc:2", "flash (remix)", "2hollis", 165_000),
            ("sc:3", "flash", "2hollis", 171_000),
            ("sc:4", "flash", "unrelated", 165_000),
            ("sc:5", "Flash", "2hollis", 164_153),
        ].into_iter().map(|(id, title, artist, duration)| serde_json::from_value(json!({
            "id": id, "title": title, "artists": [{"name": artist}], "durationMs": duration
        })).unwrap());
        let matches = catalog_soundcloud_matches(&reference, candidates);
        assert_eq!(matches.len(), 1);
        let id = &matches[0].id;
        let mut stream: ResolvedRelayStream = serde_json::from_value(json!({
            "url": "https://worker.test/v1/stream/play.m3u8?videoId=sc%3A5&title=flash",
            "source": "soundcloud", "isHls": true
        })).unwrap();
        assert!(confirm_exact_soundcloud_id(&mut stream, id).is_err());
        stream.url = "https://worker.test/v1/stream/play.m3u8?videoId=sc%3A6".to_string();
        assert!(confirm_exact_soundcloud_id(&mut stream, id).is_err());
        stream.url = "https://worker.test/v1/stream/play.m3u8?videoId=sc%3A5".to_string();
        confirm_exact_soundcloud_id(&mut stream, id).unwrap();
        stream.duration_ms = matches[0].duration_ms;
        assert!(VasyanApi::validate_relay_recording(&reference, &stream).is_ok());
    }

    #[test]
    fn classifies_dns_tls_timeout_proxy_and_offline() {
        assert_eq!(
            classify_error_text(true, "operation timed out"),
            NetErrorKind::Timeout
        );
        assert_eq!(
            classify_error_text(false, "dns error: Этот хост неизвестен. (os error 11001)"),
            NetErrorKind::Dns
        );
        assert_eq!(
            classify_error_text(false, "tunnel error: tcp connect error (os error 10061)"),
            NetErrorKind::Proxy
        );
        assert_eq!(
            classify_error_text(false, "schannel: TLS handshake failed (os error 10054)"),
            NetErrorKind::Tls
        );
        assert_eq!(
            classify_error_text(false, "network unreachable"),
            NetErrorKind::Offline
        );
    }

    #[test]
    fn pick_matching_album_rejects_unrelated_artist() {
        use crate::models::{AlbumSearchHit, TrackArtist};
        let beethoven = AlbumSearchHit {
            id: "beethoven-op68".into(),
            title: "Beethoven: Symphony No. 6 in F Major, Op. 68 \"Pastoral\"".into(),
            artists: vec![TrackArtist {
                id: None,
                name: "Kleiber, Carlos".into(),
            }],
            year: Some(2016),
            cover: None,
        };
        let real_album = AlbumSearchHit {
            id: "sixty-eight-album".into(),
            title: "In Humor and Sadness".into(),
            artists: vec![TrackArtist {
                id: None,
                name: "'68".into(),
            }],
            year: Some(2014),
            cover: None,
        };
        assert_eq!(
            pick_matching_album_id(&[beethoven.clone()], "Track 7 n", "'68"),
            None
        );
        assert_eq!(
            pick_matching_album_id(&[beethoven, real_album], "In Humor and Sadness", "'68"),
            Some("sixty-eight-album".into())
        );
    }
}

fn pick_matching_album_id(
    albums: &[crate::models::AlbumSearchHit],
    wanted_title: &str,
    wanted_artist: &str,
) -> Option<String> {
    let norm_title = normalize_name(wanted_title);
    let norm_artist = normalize_name(wanted_artist);
    let artist_tokens: Vec<&str> = norm_artist
        .split_whitespace()
        .filter(|t| !t.is_empty() && *t != "неизвестный" && *t != "артист")
        .collect();

    let artist_matches = |a: &crate::models::AlbumSearchHit| -> bool {
        if artist_tokens.is_empty() {
            return true;
        }
        let cand_artist = normalize_name(&a.artist_names());
        let cand_tokens: Vec<&str> = cand_artist.split_whitespace().collect();
        artist_tokens.iter().any(|t| cand_tokens.contains(t))
    };

    // 1. Exact title + matching artist.
    if let Some(hit) = albums
        .iter()
        .find(|a| !norm_title.is_empty() && normalize_name(&a.title) == norm_title && artist_matches(a))
    {
        return Some(hit.id.clone());
    }
    // 2. Title contains + matching artist (never fall back blindly to an unrelated artist like Beethoven Op. 68).
    if let Some(hit) = albums.iter().find(|a| {
        let ct = normalize_name(&a.title);
        !norm_title.is_empty() && ct.contains(&norm_title) && artist_matches(a)
    }) {
        return Some(hit.id.clone());
    }
    // 3. Only if exact title matches without artist metadata.
    if artist_tokens.is_empty() {
        return albums
            .iter()
            .find(|a| normalize_name(&a.title) == norm_title)
            .map(|a| a.id.clone());
    }
    None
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
