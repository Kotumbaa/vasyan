pub mod api;
pub mod catalog_search;
pub mod audio;
pub mod cover;
pub mod download;
pub mod innertube;
pub mod lan_connect;
pub mod listening;
pub mod logger;
pub mod models;
pub mod playback_core;
pub mod recording;
pub mod storage;
pub mod stream_resolver;
#[cfg(any(windows, target_os = "macos"))]
pub mod updater;
pub mod youtube_auth;
pub mod yt_dlp;
