use crate::models::AuthSession;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::RwLock;
use std::time::SystemTime;

static CUSTOM_DATA_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Override the application data directory (e.g., Android `context.filesDir`).
pub fn set_app_data_dir(dir: PathBuf) {
    if let Ok(mut guard) = CUSTOM_DATA_DIR.write() {
        *guard = Some(dir);
    }
}

fn default_volume() -> f32 {
    0.5
}

fn default_exploration() -> f32 {
    0.5
}

fn default_vibe() -> String {
    "all".to_string()
}

fn default_platform() -> String {
    "youtube".to_string()
}

fn default_cache_mb() -> u64 {
    512
}

fn default_smooth_transition() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[cfg(target_os = "macos")]
    #[serde(default)]
    pub opaque_background: bool,
    #[cfg(any(windows, target_os = "macos"))]
    #[serde(default)]
    pub update_channel: crate::updater::UpdateChannel,
    #[cfg(any(windows, target_os = "macos"))]
    #[serde(default)]
    pub dismissed_version: Option<String>,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default = "default_vibe")]
    pub wave_vibe: String,
    #[serde(default = "default_exploration")]
    pub wave_exploration: f32,
    #[serde(default = "default_platform")]
    pub preferred_platform: String,
    #[serde(default = "default_cache_mb")]
    pub cache_max_mb: u64,
    #[serde(default = "default_smooth_transition")]
    pub smooth_transition: bool,
    #[serde(default)]
    pub use_railway_server: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            #[cfg(any(windows, target_os = "macos"))]
            update_channel: Default::default(),
            #[cfg(any(windows, target_os = "macos"))]
            dismissed_version: None,
            #[cfg(target_os = "macos")]
            opaque_background: false,
            volume: default_volume(),
            wave_vibe: default_vibe(),
            wave_exploration: 0.5,
            preferred_platform: default_platform(),
            cache_max_mb: default_cache_mb(),
            smooth_transition: default_smooth_transition(),
            use_railway_server: false,
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    if let Ok(guard) = CUSTOM_DATA_DIR.read() {
        if let Some(dir) = guard.as_ref() {
            return dir.join("vasyan-rs");
        }
    }
    #[cfg(target_os = "macos")]
    let base = std::env::home_dir().expect("macOS home directory").join("Library/Application Support");
    #[cfg(not(target_os = "macos"))]
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("vasyan-rs")
}

fn cache_dir() -> PathBuf {
    if let Ok(guard) = CUSTOM_DATA_DIR.read() {
        if let Some(dir) = guard.as_ref() {
            return dir.join("vasyan-rs").join("cache");
        }
    }
    #[cfg(target_os = "macos")]
    let base = std::env::home_dir().expect("macOS home directory").join("Library/Caches");
    #[cfg(not(target_os = "macos"))]
    let base = std::env::var("LOCALAPPDATA")
        .or_else(|_| std::env::var("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("vasyan-rs").join("cache")
}

fn session_path() -> PathBuf {
    app_data_dir().join("session.json")
}

fn settings_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

fn loudness_path() -> PathBuf {
    app_data_dir().join("loudness.json")
}

fn youtube_oauth_path() -> PathBuf {
    app_data_dir().join("youtube_oauth.json")
}

fn yandex_oauth_path() -> PathBuf {
    app_data_dir().join("yandex_oauth.json")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YandexOAuthSession {
    pub token: String,
    #[serde(default)]
    pub login: Option<String>,
    #[serde(default)]
    pub has_plus: bool,
}

pub fn load_yandex_oauth() -> Option<YandexOAuthSession> {
    let content = fs::read_to_string(yandex_oauth_path()).ok()?;
    let parsed: YandexOAuthSession = serde_json::from_str(&content).ok()?;
    if parsed.token.trim().is_empty() {
        None
    } else {
        Some(parsed)
    }
}

pub fn save_yandex_oauth(session: &YandexOAuthSession) -> Result<(), String> {
    let path = yandex_oauth_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку для токена Яндекс Музыки: {e}"))?;
    }
    let json = serde_json::to_string_pretty(session)
        .map_err(|e| format!("Ошибка сериализации токена Яндекс Музыки: {e}"))?;
    fs::write(&path, json)
        .map_err(|e| format!("Не удалось сохранить токен Яндекс Музыки: {e}"))?;
    Ok(())
}

pub fn clear_yandex_oauth() {
    let _ = fs::remove_file(yandex_oauth_path());
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YouTubeOAuthSession {
    pub refresh_token: String,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub expires_at_unix: i64,
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
}

pub fn load_youtube_oauth() -> Option<YouTubeOAuthSession> {
    let content = fs::read_to_string(youtube_oauth_path()).ok()?;
    let parsed: YouTubeOAuthSession = serde_json::from_str(&content).ok()?;
    if parsed.refresh_token.trim().is_empty() {
        None
    } else {
        Some(parsed)
    }
}

pub fn save_youtube_oauth(session: Option<&YouTubeOAuthSession>) {
    let path = youtube_oauth_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    match session {
        Some(s) => {
            if let Ok(json) = serde_json::to_string_pretty(s) {
                let _ = fs::write(path, json);
            }
        }
        None => {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn load_settings() -> AppSettings {
    let path = settings_path();
    let Ok(content) = fs::read_to_string(path) else {
        return AppSettings::default();
    };
    serde_json::from_str(&content).unwrap_or_default()
}

pub fn save_settings(settings: &AppSettings) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = fs::write(path, json);
    }
}

pub fn load_session() -> Option<AuthSession> {
    let path = session_path();
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn save_session(session: Option<&AuthSession>) {
    let path = session_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    match session {
        Some(s) => {
            if let Ok(json) = serde_json::to_string_pretty(s) {
                let _ = fs::write(path, json);
            }
        }
        None => {
            let _ = fs::remove_file(path);
        }
    }
}

fn searches_path(uid: &str) -> PathBuf {
    app_data_dir().join(format!("searches-{:x}.json", Sha256::digest(uid.as_bytes())))
}

pub fn load_searches(uid: &str) -> Vec<String> {
    fs::read(searches_path(uid)).ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn save_searches(uid: &str, queries: &[String]) {
    let path = searches_path(uid);
    if queries.is_empty() {
        let _ = fs::remove_file(path);
    } else if let Ok(bytes) = serde_json::to_vec(queries) {
        let _ = fs::create_dir_all(app_data_dir());
        let _ = fs::write(path, bytes);
    }
}

fn recording_cache_name(track_id: &str) -> String {
    // Older YouTube entries may contain an unverified SoundCloud substitution.
    let version = if crate::innertube::normalize_video_id(track_id).is_ok() { 3 } else { 2 };
    format!("recording-v{version}-{:x}.bin", Sha256::digest(track_id.as_bytes()))
}

pub fn load_cached_audio(track_id: &str) -> Option<Vec<u8>> {
    if track_id.is_empty() {
        return None;
    }
    let path = cache_dir().join(recording_cache_name(track_id));
    let bytes = fs::read(path).ok()?;
    if bytes.is_empty() {
        None
    } else {
        Some(bytes)
    }
}

pub fn has_cached_audio(track_id: &str) -> bool {
    if track_id.is_empty() {
        return false;
    }
    let path = cache_dir().join(recording_cache_name(track_id));
    fs::metadata(&path).map(|m| m.is_file() && m.len() > 0).unwrap_or(false)
}

pub fn save_cached_audio(track_id: &str, bytes: &[u8], max_mb: u64) {
    if track_id.is_empty() || bytes.is_empty() {
        return;
    }
    let dir = cache_dir();
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join(recording_cache_name(track_id));
    let Ok(mut temp) = tempfile::NamedTempFile::new_in(&dir) else {
        return;
    };
    if temp.write_all(bytes).is_err() || temp.persist(&path).is_err() {
        return;
    }

    let max_bytes = max_mb.max(16) * 1024 * 1024;
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, SystemTime)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            if e.path().extension().and_then(|ext| ext.to_str()) != Some("bin") {
                return None;
            }
            let meta = e.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            Some((e.path(), meta.len(), modified))
        })
        .collect();

    let mut total: u64 = files.iter().map(|(_, len, _)| *len).sum();
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|(_, _, modified)| *modified);
    for (p, len, _) in files {
        if total <= max_bytes {
            break;
        }
        if p != path && fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

pub fn audio_cache_stats() -> (usize, u64) {
    let dir = cache_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return (0, 0);
    };
    let mut count = 0usize;
    let mut total = 0u64;
    for entry in entries.flatten() {
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                count += 1;
                total += meta.len();
            }
        }
    }
    (count, total)
}

pub fn clear_audio_cache() -> usize {
    let dir = cache_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() && fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

pub fn load_loudness_map() -> HashMap<String, f32> {
    let path = loudness_path();
    let Ok(content) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str(&content).unwrap_or_default()
}

pub fn save_loudness_map(map: &HashMap<String, f32>) {
    let path = loudness_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let trimmed: HashMap<&String, &f32> = map.iter().take(2000).collect();
    if let Ok(json) = serde_json::to_string(&trimmed) {
        let _ = fs::write(path, json);
    }
}

pub fn load_lyrics_offsets() -> HashMap<String, i32> {
    let path = app_data_dir().join("lyrics_offsets.json");
    let mut offsets: HashMap<String, i32> = fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    offsets.retain(|_, ms| *ms != 0 && (-60_000..=60_000).contains(ms));
    offsets
}

/// Run on the blocking pool. Serialize writes and reject out-of-order snapshots.
pub fn save_lyrics_offsets(revision: u64, offsets: &HashMap<String, i32>) -> std::io::Result<()> {
    static LAST_WRITE: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
    let mut latest = LAST_WRITE.lock().unwrap_or_else(|e| e.into_inner());
    if revision <= *latest {
        return Ok(());
    }
    let dir = app_data_dir();
    fs::create_dir_all(&dir)?;
    let tmp = dir.join("lyrics_offsets.json.tmp");
    fs::write(&tmp, serde_json::to_vec(offsets)?)?;
    fs::rename(tmp, dir.join("lyrics_offsets.json"))?;
    *latest = revision;
    Ok(())
}
