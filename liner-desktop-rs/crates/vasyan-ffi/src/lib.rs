use reqwest::Client;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::runtime::Runtime;
use vasyan_core::api::LinerApi;
use vasyan_core::models::{Track, TrackArtist};
use vasyan_core::youtube_auth::{DeviceCodeInfo, DevicePollStatus};

uniffi::setup_scaffolding!();

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static HTTP_CLIENT: OnceLock<Client> = OnceLock::new();

fn runtime() -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("Failed to create vasyan-ffi Tokio runtime")
    })
}

fn http_client() -> &'static Client {
    HTTP_CLIENT.get_or_init(|| {
        Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .build()
            .expect("Failed to create vasyan-ffi reqwest client")
    })
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("{detail}")]
    Message { detail: String },
}

impl From<String> for FfiError {
    fn from(detail: String) -> Self {
        Self::Message { detail }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiResolvedStream {
    pub url: String,
    pub is_hls: bool,
    pub source: String,
    pub loudness_db: Option<f32>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDownloadResult {
    pub bytes_written: u64,
    pub loudness_db: Option<f32>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiYouTubeDeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub expires_in: u64,
    pub interval: u64,
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum FfiYouTubePollStatus {
    Pending,
    SlowDown,
    Authorized,
    Expired { reason: String },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiHttpHeader {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiHttpResponse {
    pub status: u16,
    pub body: String,
    pub headers: Vec<FfiHttpHeader>,
}

/// Shared cross-platform API client backed by `vasyan-core::api::LinerApi`
/// (reqwest + rustls-tls + HTTP/2 + resilient direct-IPv4 fallback).
#[derive(uniffi::Object)]
pub struct VasyanApiClient {
    api: LinerApi,
}

#[uniffi::export]
impl VasyanApiClient {
    #[uniffi::constructor]
    pub fn new(base_url: String) -> Arc<Self> {
        let _ = runtime();
        Arc::new(Self {
            api: LinerApi::with_base_url(base_url, None),
        })
    }

    pub fn execute_raw(
        &self,
        method: String,
        url: String,
        headers: Vec<FfiHttpHeader>,
        body: Option<String>,
    ) -> Result<FfiHttpResponse, FfiError> {
        let pairs: Vec<(String, String)> =
            headers.into_iter().map(|h| (h.name, h.value)).collect();
        let res = runtime()
            .block_on(self.api.execute_raw(&method, &url, &pairs, body.as_deref()))
            .map_err(FfiError::from)?;
        Ok(FfiHttpResponse {
            status: res.status,
            body: res.body,
            headers: res
                .headers
                .into_iter()
                .map(|(name, value)| FfiHttpHeader { name, value })
                .collect(),
        })
    }

    pub fn popular_json(&self) -> Result<String, FfiError> {
        let tracks = runtime()
            .block_on(self.api.get_popular())
            .map_err(FfiError::from)?;
        serde_json::to_string(&tracks).map_err(|e| FfiError::from(e.to_string()))
    }

    pub fn resolve_relay_stream(
        &self,
        video_id: String,
        title: String,
        artist: String,
        duration_ms: Option<u64>,
    ) -> Result<FfiResolvedStream, FfiError> {
        let track = Track {
            id: video_id,
            title,
            artists: if artist.is_empty() {
                Vec::new()
            } else {
                vec![TrackArtist {
                    id: None,
                    name: artist,
                }]
            },
            album: None,
            duration_ms: duration_ms.unwrap_or(0),
            cover: None,
        };
        let resolved = runtime()
            .block_on(self.api.resolve_stream(&track))
            .map_err(FfiError::from)?;
        Ok(FfiResolvedStream {
            url: resolved.url,
            is_hls: resolved.is_hls,
            source: resolved.source,
            loudness_db: resolved.loudness_db,
        })
    }
}

/// Initializes the shared Rust core data directory (pass Android `context.filesDir.absolutePath`).
#[uniffi::export]
pub fn init_vasyan_core(data_dir: String) {
    vasyan_core::storage::set_app_data_dir(PathBuf::from(data_dir));
    let _ = runtime();
    let _ = http_client();
}

/// Returns the version string of the embedded `vasyan-core` engine.
#[uniffi::export]
pub fn vasyan_core_version() -> String {
    format!("vasyan-core {}", env!("CARGO_PKG_VERSION"))
}

/// Resolves a direct YouTube audio stream via Innertube (`TVHTML5` OAuth -> `VISIONOS` -> `ANDROID_VR` -> `IOS`).
/// Pass `verify_stream = false` on mobile to avoid an extra googlevideo probe round-trip.
#[uniffi::export]
pub fn resolve_youtube_audio(
    video_id: String,
    verify_stream: bool,
) -> Result<FfiResolvedStream, FfiError> {
    let resolved = runtime()
        .block_on(vasyan_core::innertube::resolve_youtube_audio_with_options(
            http_client(),
            &video_id,
            verify_stream,
        ))
        .map_err(FfiError::from)?;
    Ok(FfiResolvedStream {
        url: resolved.url,
        is_hls: resolved.is_hls,
        source: resolved.source,
        loudness_db: resolved.loudness_db,
    })
}

/// Downloads a progressive or HLS audio stream to `dest_path` (including `#EXT-X-MAP` init segment)
/// and measures ITU-R BS.1770 loudness via Symphonia.
#[uniffi::export]
pub fn download_stream_to_file(
    url: String,
    is_hls: bool,
    dest_path: String,
) -> Result<FfiDownloadResult, FfiError> {
    let dest = PathBuf::from(dest_path);
    let result = runtime()
        .block_on(vasyan_core::download::download_url_to_file(
            http_client(),
            &url,
            is_hls,
            &dest,
        ))
        .map_err(FfiError::from)?;
    Ok(FfiDownloadResult {
        bytes_written: result.bytes_written,
        loudness_db: result.loudness_db,
    })
}

/// Measures ITU-R BS.1770 loudness (dB) of a local audio file via Symphonia.
#[uniffi::export]
pub fn measure_file_loudness_db(file_path: String) -> Option<f32> {
    let bytes = std::fs::read(&file_path).ok()?;
    vasyan_core::audio::measure_bytes_loudness_db(Arc::new(bytes))
}

/// Returns true if a YouTube TV OAuth session is persisted on disk.
#[uniffi::export]
pub fn youtube_oauth_is_connected() -> bool {
    vasyan_core::youtube_auth::is_signed_in_on_disk()
}

/// Clears the persisted YouTube TV OAuth session.
#[uniffi::export]
pub fn youtube_oauth_disconnect() {
    runtime().block_on(vasyan_core::youtube_auth::set_session(None));
}

/// Starts YouTube TV OAuth Device Code flow (`google.com/device`).
#[uniffi::export]
pub fn youtube_oauth_start_device_flow() -> Result<FfiYouTubeDeviceCode, FfiError> {
    let info = runtime()
        .block_on(vasyan_core::youtube_auth::start_device_flow(http_client()))
        .map_err(FfiError::from)?;
    Ok(FfiYouTubeDeviceCode {
        device_code: info.device_code,
        user_code: info.user_code,
        verification_url: info.verification_url,
        expires_in: info.expires_in,
        interval: info.interval,
        client_id: info.client_id,
        client_secret: info.client_secret,
    })
}

/// Polls Google's OAuth token endpoint once and persists the session on authorization.
#[uniffi::export]
pub fn youtube_oauth_poll_token(
    info: FfiYouTubeDeviceCode,
) -> Result<FfiYouTubePollStatus, FfiError> {
    let core_info = DeviceCodeInfo {
        device_code: info.device_code,
        user_code: info.user_code,
        verification_url: info.verification_url,
        expires_in: info.expires_in,
        interval: info.interval,
        client_id: info.client_id,
        client_secret: info.client_secret,
    };
    let status = runtime()
        .block_on(vasyan_core::youtube_auth::poll_device_token(
            http_client(),
            &core_info,
        ))
        .map_err(FfiError::from)?;
    match status {
        DevicePollStatus::Pending => Ok(FfiYouTubePollStatus::Pending),
        DevicePollStatus::SlowDown => Ok(FfiYouTubePollStatus::SlowDown),
        DevicePollStatus::Authorized(session) => {
            runtime().block_on(vasyan_core::youtube_auth::set_session(Some(session)));
            Ok(FfiYouTubePollStatus::Authorized)
        }
        DevicePollStatus::Expired(reason) => Ok(FfiYouTubePollStatus::Expired { reason }),
    }
}
