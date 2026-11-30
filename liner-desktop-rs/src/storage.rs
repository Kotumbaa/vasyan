use crate::models::AuthSession;
use std::fs;
use std::path::PathBuf;

fn session_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("vasyan-rs").join("session.json")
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
