use crate::logger;
use crate::storage::{self, YouTubeOAuthSession};
use reqwest::Client;
use serde::Deserialize;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

pub const TVHTML5_USER_AGENT: &str = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version";
const DEFAULT_TV_CLIENT_ID: &str =
    "861556708454-d6dlm3lh05idd8npek18k6be8ba3oc68.apps.googleusercontent.com";
const DEFAULT_TV_CLIENT_SECRET: &str = "SboVhoG9s0rNafixCSGGKXAT";
const DEFAULT_TV_CLIENT_VERSION: &str = "7.20261206.19.00";
const TV_CONFIG_TTL: Duration = Duration::from_secs(6 * 3600);
const OAUTH_SCOPE: &str =
    "http://gdata.youtube.com https://www.googleapis.com/auth/youtube-paid-content";

#[derive(Debug, Clone)]
pub struct TvOAuthConfig {
    pub client_id: String,
    pub client_secret: String,
    pub client_version: String,
}

impl Default for TvOAuthConfig {
    fn default() -> Self {
        Self {
            client_id: DEFAULT_TV_CLIENT_ID.to_string(),
            client_secret: DEFAULT_TV_CLIENT_SECRET.to_string(),
            client_version: DEFAULT_TV_CLIENT_VERSION.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeviceCodeInfo {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub expires_in: u64,
    pub interval: u64,
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Debug, Clone)]
pub enum DevicePollStatus {
    Pending,
    SlowDown,
    Authorized(YouTubeOAuthSession),
    Expired(String),
}

static TV_CONFIG_CACHE: OnceLock<Mutex<Option<(TvOAuthConfig, Instant)>>> = OnceLock::new();
static OAUTH_SESSION: OnceLock<Mutex<Option<YouTubeOAuthSession>>> = OnceLock::new();

fn session_lock() -> &'static Mutex<Option<YouTubeOAuthSession>> {
    OAUTH_SESSION.get_or_init(|| Mutex::new(storage::load_youtube_oauth()))
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Checks persisted disk state for whether a YouTube OAuth refresh token exists.
pub fn is_signed_in_on_disk() -> bool {
    storage::load_youtube_oauth().is_some()
}

/// Updates the in-memory and on-disk YouTube OAuth session.
pub async fn set_session(session: Option<YouTubeOAuthSession>) {
    let mut guard = session_lock().lock().await;
    storage::save_youtube_oauth(session.as_ref());
    *guard = session;
}

/// Extracts TVHTML5 client credentials and version from `youtube.com/tv` HTML,
/// falling back to defaults if YouTube changes its inline markup.
pub fn parse_tv_oauth_config(html: &str) -> TvOAuthConfig {
    let mut cfg = TvOAuthConfig::default();

    if let Some(ver) = extract_quoted_value(html, "INNERTUBE_CLIENT_VERSION") {
        if !ver.is_empty() {
            cfg.client_version = ver;
        }
    }

    if let Some((cid, secret)) = extract_tv_client_pair(html) {
        cfg.client_id = cid;
        cfg.client_secret = secret;
    }

    cfg
}

fn extract_quoted_value(text: &str, key: &str) -> Option<String> {
    let idx = text.find(key)?;
    let rest = &text[idx + key.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let quote = after.as_bytes().first().copied()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let body = &after[1..];
    let end = body.find(quote as char)?;
    Some(body[..end].to_string())
}

fn extract_tv_client_pair(html: &str) -> Option<(String, String)> {
    let marker = "clientId:\"";
    let mut search_from = 0usize;
    while let Some(rel) = html[search_from..].find(marker) {
        let id_start = search_from + rel + marker.len();
        let Some(id_end_rel) = html[id_start..].find('"') else {
            break;
        };
        let client_id = &html[id_start..id_start + id_end_rel];
        let after_id = &html[id_start + id_end_rel + 1..];
        let window_len = after_id.len().min(80);
        let snippet = &after_id[..window_len];
        if client_id.ends_with(".apps.googleusercontent.com") {
            if let Some(q1) = snippet.find(":\"") {
                let sec_start = q1 + 2;
                if let Some(sec_end) = snippet[sec_start..].find('"') {
                    let secret = &snippet[sec_start..sec_start + sec_end];
                    if secret.len() >= 16 {
                        return Some((client_id.to_string(), secret.to_string()));
                    }
                }
            }
        }
        search_from = id_start + id_end_rel + 1;
    }
    None
}

/// Fetches and caches the live `TVHTML5` OAuth config from `youtube.com/tv`.
pub async fn fetch_tv_oauth_config(client: &Client) -> TvOAuthConfig {
    let cache = TV_CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    {
        let guard = cache.lock().await;
        if let Some((cfg, fetched_at)) = &*guard {
            if fetched_at.elapsed() < TV_CONFIG_TTL {
                return cfg.clone();
            }
        }
    }

    let fetched = match client
        .get("https://www.youtube.com/tv")
        .timeout(Duration::from_secs(6))
        .header("User-Agent", TVHTML5_USER_AGENT)
        .send()
        .await
    {
        Ok(res) if res.status().is_success() => res
            .text()
            .await
            .map(|html| parse_tv_oauth_config(&html))
            .unwrap_or_default(),
        _ => TvOAuthConfig::default(),
    };

    let mut guard = cache.lock().await;
    *guard = Some((fetched.clone(), Instant::now()));
    fetched
}

#[derive(Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_url: String,
    #[serde(default = "default_expires_in")]
    expires_in: u64,
    #[serde(default = "default_interval")]
    interval: u64,
}

fn default_expires_in() -> u64 {
    1800
}

fn default_interval() -> u64 {
    5
}

/// Starts OAuth 2.0 Device Code flow for YouTube TV (`google.com/device`).
pub async fn start_device_flow(client: &Client) -> Result<DeviceCodeInfo, String> {
    let cfg = fetch_tv_oauth_config(client).await;
    let res = client
        .post("https://www.youtube.com/o/oauth2/device/code")
        .timeout(Duration::from_secs(10))
        .form(&[
            ("client_id", cfg.client_id.as_str()),
            ("scope", OAUTH_SCOPE),
        ])
        .send()
        .await
        .map_err(|e| format!("Ошибка запроса кода YouTube: {e}"))?;

    if !res.status().is_success() {
        let status = res.status();
        let body = res.text().await.unwrap_or_default();
        return Err(format!("YouTube device/code HTTP {status}: {body}"));
    }

    let parsed: DeviceCodeResponse = res
        .json()
        .await
        .map_err(|e| format!("Некорректный ответ device/code: {e}"))?;

    Ok(DeviceCodeInfo {
        device_code: parsed.device_code,
        user_code: parsed.user_code,
        verification_url: parsed.verification_url,
        expires_in: parsed.expires_in,
        interval: parsed.interval.max(3),
        client_id: cfg.client_id,
        client_secret: cfg.client_secret,
    })
}

#[derive(Deserialize)]
struct TokenSuccessResponse {
    access_token: String,
    #[serde(default = "default_token_expires")]
    expires_in: i64,
    #[serde(default)]
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct TokenErrorResponse {
    error: String,
    #[serde(default)]
    error_description: Option<String>,
}

fn default_token_expires() -> i64 {
    3600
}

/// Polls Google's OAuth token endpoint once for device-code completion.
pub async fn poll_device_token(
    client: &Client,
    info: &DeviceCodeInfo,
) -> Result<DevicePollStatus, String> {
    let res = client
        .post("https://www.youtube.com/o/oauth2/token")
        .timeout(Duration::from_secs(10))
        .form(&[
            ("client_id", info.client_id.as_str()),
            ("client_secret", info.client_secret.as_str()),
            ("code", info.device_code.as_str()),
            ("grant_type", "http://oauth.net/grant_type/device/1.0"),
        ])
        .send()
        .await
        .map_err(|e| format!("Сетевая ошибка OAuth YouTube: {e}"))?;

    let status = res.status();
    let text = res
        .text()
        .await
        .map_err(|e| format!("Ошибка чтения ответа OAuth: {e}"))?;

    if status.is_success() {
        let tok: TokenSuccessResponse = serde_json::from_str(&text)
            .map_err(|e| format!("Некорректный токен OAuth: {e}"))?;
        let refresh_token = tok
            .refresh_token
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Google не вернул refresh_token".to_string())?;
        let session = YouTubeOAuthSession {
            refresh_token,
            access_token: Some(tok.access_token),
            expires_at_unix: now_unix_secs() + tok.expires_in.max(60),
            client_id: info.client_id.clone(),
            client_secret: info.client_secret.clone(),
        };
        set_session(Some(session.clone())).await;
        logger::log("yt_auth", "YouTube TV OAuth signed in successfully");
        return Ok(DevicePollStatus::Authorized(session));
    }

    if let Ok(err) = serde_json::from_str::<TokenErrorResponse>(&text) {
        return match err.error.as_str() {
            "authorization_pending" => Ok(DevicePollStatus::Pending),
            "slow_down" => Ok(DevicePollStatus::SlowDown),
            "expired_token" | "access_denied" => Ok(DevicePollStatus::Expired(
                err.error_description.unwrap_or(err.error),
            )),
            other => Err(format!(
                "YouTube OAuth error: {other} ({})",
                err.error_description.unwrap_or_default()
            )),
        };
    }

    Err(format!("YouTube OAuth HTTP {status}: {text}"))
}

/// Returns a valid `Bearer` access token and `TVHTML5` config if signed in,
/// refreshing the token automatically when expired.
pub async fn get_valid_access_token(client: &Client) -> Option<(String, TvOAuthConfig)> {
    let mut current = {
        let guard = session_lock().lock().await;
        guard.clone()?
    };

    let cfg = fetch_tv_oauth_config(client).await;
    let now = now_unix_secs();
    if let Some(ref token) = current.access_token {
        if !token.is_empty() && current.expires_at_unix > now + 60 {
            return Some((token.clone(), cfg));
        }
    }

    let cid = if current.client_id.is_empty() {
        cfg.client_id.clone()
    } else {
        current.client_id.clone()
    };
    let csec = if current.client_secret.is_empty() {
        cfg.client_secret.clone()
    } else {
        current.client_secret.clone()
    };

    let res = match client
        .post("https://www.youtube.com/o/oauth2/token")
        .timeout(Duration::from_secs(8))
        .form(&[
            ("client_id", cid.as_str()),
            ("client_secret", csec.as_str()),
            ("refresh_token", current.refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            logger::log("yt_auth", format!("Token refresh network error: {e}"));
            return None;
        }
    };

    let status = res.status();
    let text = res.text().await.unwrap_or_default();
    if !status.is_success() {
        logger::log("yt_auth", format!("Token refresh HTTP {status}: {text}"));
        if text.contains("invalid_grant") {
            set_session(None).await;
        }
        return None;
    }

    let Ok(tok) = serde_json::from_str::<TokenSuccessResponse>(&text) else {
        logger::log("yt_auth", "Failed to parse refreshed YouTube token JSON");
        return None;
    };

    current.access_token = Some(tok.access_token.clone());
    current.expires_at_unix = now + tok.expires_in.max(60);
    set_session(Some(current)).await;
    Some((tok.access_token, cfg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_tv_oauth_config_extracts_credentials() {
        let html = r#"
            <script>
            var oa={clientId:"861556708454-testclient123.apps.googleusercontent.com",u:"TestSecretValue123456"};
            ytcfg.set({"INNERTUBE_CLIENT_VERSION":"7.20261206.19.00"});
            </script>
        "#;
        let cfg = parse_tv_oauth_config(html);
        assert_eq!(
            cfg.client_id,
            "861556708454-testclient123.apps.googleusercontent.com"
        );
        assert_eq!(cfg.client_secret, "TestSecretValue123456");
        assert_eq!(cfg.client_version, "7.20261206.19.00");
    }
}
