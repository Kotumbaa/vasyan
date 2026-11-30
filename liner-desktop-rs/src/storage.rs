use crate::models::AuthSession;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

fn default_volume() -> f32 {
    0.5
}

fn default_vibe() -> String {
    "all".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default = "default_vibe")]
    pub wave_vibe: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            volume: default_volume(),
            wave_vibe: default_vibe(),
        }
    }
}

fn app_data_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("vasyan-rs")
}

fn session_path() -> PathBuf {
    app_data_dir().join("session.json")
}

fn settings_path() -> PathBuf {
    app_data_dir().join("settings.json")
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
