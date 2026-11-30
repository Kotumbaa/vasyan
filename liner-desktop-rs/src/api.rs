use crate::models::{
    AuthSession, DailyMixItem, DailyMixesResponse, LikedTracksPage, PlaylistsResponse,
    PopularTracksResponse, ResolvedRelayStream, SearchResponse, Track, UserPlaylist, WaveResponse,
};
use crate::storage;
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::RwLock;

pub const DEFAULT_API_BASE_URL: &str = "https://liner-worker.vasyan.workers.dev";

#[derive(Clone)]
pub struct LinerApi {
    client: Client,
    base_url: String,
    session: Arc<RwLock<Option<AuthSession>>>,
}

impl LinerApi {
    pub fn new(initial_session: Option<AuthSession>) -> Self {
        let client = Client::builder()
            .user_agent("vasyan-desktop-rs/0.1.0")
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .expect("Failed to build HTTP client");
        Self {
            client,
            base_url: DEFAULT_API_BASE_URL.to_string(),
            session: Arc::new(RwLock::new(initial_session)),
        }
    }

    pub fn http(&self) -> &Client {
        &self.client
    }

    pub async fn login(&self, email: String, password: String) -> Result<AuthSession, String> {
        let url = format!("{}/v1/auth/login", self.base_url);
        let res = self
            .client
            .post(&url)
            .json(&json!({ "email": email, "password": password }))
            .send()
            .await
            .map_err(|e| format!("Сетевая ошибка: {e}"))?;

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
        storage::save_session(Some(&sess));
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
            let _ = self
                .client
                .post(&url)
                .json(&json!({ "refreshToken": refresh_token }))
                .send()
                .await;
        }
        *self.session.write().await = None;
        storage::save_session(None);
    }

    async fn refresh_access_token(&self) -> Result<String, String> {
        let refresh_token = self
            .session
            .read()
            .await
            .as_ref()
            .map(|s| s.refresh_token.clone())
            .ok_or_else(|| "Нет refresh-токена".to_string())?;

        let url = format!("{}/v1/auth/refresh", self.base_url);
        let res = self
            .client
            .post(&url)
            .json(&json!({ "refreshToken": refresh_token }))
            .send()
            .await
            .map_err(|e| format!("Ошибка refresh: {e}"))?;

        if !res.status().is_success() {
            return Err(format!("Refresh отклонён: {}", res.status()));
        }

        let updated: AuthSession = res
            .json()
            .await
            .map_err(|e| format!("Ошибка парсинга refresh: {e}"))?;
        let token = updated.access_token.clone();
        *self.session.write().await = Some(updated.clone());
        storage::save_session(Some(&updated));
        Ok(token)
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let token = self
            .session
            .read()
            .await
            .as_ref()
            .map(|s| s.access_token.clone());

        let url = format!("{}{}", self.base_url, path);
        let mut req = self.client.get(&url);
        if let Some(ref tok) = token {
            req = req.bearer_auth(tok);
        }
        let mut res = req
            .send()
            .await
            .map_err(|e| format!("Ошибка сети: {e}"))?;

        if res.status() == reqwest::StatusCode::UNAUTHORIZED {
            if let Ok(new_tok) = self.refresh_access_token().await {
                res = self
                    .client
                    .get(&url)
                    .bearer_auth(new_tok)
                    .send()
                    .await
                    .map_err(|e| format!("Ошибка сети: {e}"))?;
            }
        }

        if !res.status().is_success() {
            let status = res.status();
            let text = res.text().await.unwrap_or_default();
            return Err(format!("HTTP {status}: {text}"));
        }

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
        let token = self
            .session
            .read()
            .await
            .as_ref()
            .map(|s| s.access_token.clone());

        let url = format!("{}/v1/me/recommendations/wave", self.base_url);
        let body = json!({
            "vibe": vibe,
            "excludeIds": exclude_ids,
            "limit": 25,
        });

        let mut req = self.client.post(&url).json(&body);
        if let Some(ref tok) = token {
            req = req.bearer_auth(tok);
        }
        let mut res = req
            .send()
            .await
            .map_err(|e| format!("Ошибка сети (wave): {e}"))?;

        if res.status() == reqwest::StatusCode::UNAUTHORIZED {
            if let Ok(new_tok) = self.refresh_access_token().await {
                res = self
                    .client
                    .post(&url)
                    .bearer_auth(new_tok)
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| format!("Ошибка сети (wave): {e}"))?;
            }
        }

        if !res.status().is_success() {
            let status = res.status();
            let text = res.text().await.unwrap_or_default();
            return Err(format!("HTTP {status}: {text}"));
        }

        let resp: WaveResponse = res
            .json()
            .await
            .map_err(|e| format!("Ошибка JSON (wave): {e}"))?;
        Ok(resp.items)
    }

    pub async fn search_tracks(&self, query: &str) -> Result<Vec<Track>, String> {
        let resp: SearchResponse = self
            .get_json(&format!(
                "/v1/catalog/search?q={}&type=all",
                url_encode(query)
            ))
            .await?;
        Ok(resp
            .items
            .into_iter()
            .filter_map(|i| i.into_track())
            .collect())
    }

    pub async fn list_liked_tracks(&self) -> Result<Vec<Track>, String> {
        let resp: LikedTracksPage = self.get_json("/v1/me/library/tracks?limit=200").await?;
        Ok(resp.items.into_iter().map(|i| i.track).collect())
    }

    pub async fn list_playlists(&self) -> Result<Vec<UserPlaylist>, String> {
        let resp: PlaylistsResponse = self.get_json("/v1/me/playlists").await?;
        Ok(resp.items)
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
