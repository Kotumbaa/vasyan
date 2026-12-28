use reqwest::Client;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::runtime::Runtime;
use vasyan_core::api::VasyanApi;
use vasyan_core::lan_connect::{
    LanCommandPayload, LanConnectHandle, LanPlaybackStatePayload,
};
use vasyan_core::models::{AuthSession, Track, TrackArtist};
use vasyan_core::playback_core::{PlaybackCore, RepeatMode};
use vasyan_core::stream_resolver::{PlatformPriority, StreamResolver};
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
pub struct FfiAuthUser {
    pub id: String,
    pub email: String,
    pub username: String,
    pub display_name: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiAuthSession {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
    pub user: Option<FfiAuthUser>,
}

impl From<AuthSession> for FfiAuthSession {
    fn from(s: AuthSession) -> Self {
        Self {
            access_token: s.access_token,
            refresh_token: s.refresh_token,
            expires_at: s.expires_at,
            user: s.user.map(|u| FfiAuthUser {
                id: u.id,
                email: u.email,
                username: u.username,
                display_name: u.display_name,
            }),
        }
    }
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

/// Shared cross-platform API client backed by `vasyan-core::api::VasyanApi`
/// (reqwest + rustls-tls + HTTP/2 + resilient direct-IPv4 fallback).
#[derive(uniffi::Object)]
pub struct VasyanApiClient {
    api: VasyanApi,
}

#[uniffi::export]
impl VasyanApiClient {
    #[uniffi::constructor]
    pub fn new(base_url: String) -> Arc<Self> {
        let _ = runtime();
        Arc::new(Self {
            api: VasyanApi::with_base_url(base_url, None),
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

    pub fn login(
        &self,
        email: String,
        password: String,
    ) -> Result<FfiAuthSession, FfiError> {
        let session = runtime()
            .block_on(self.api.login(email, password))
            .map_err(FfiError::from)?;
        Ok(session.into())
    }

    pub fn register(
        &self,
        email: String,
        password: String,
        username: String,
    ) -> Result<FfiAuthSession, FfiError> {
        let session = runtime()
            .block_on(self.api.register(email, password, username))
            .map_err(FfiError::from)?;
        Ok(session.into())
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

/// Cross-platform stream resolver with LRU cache, platform priority, `sp:*` YT Music matching,
/// and 600ms YT-vs-Relay racing.
#[derive(uniffi::Object)]
pub struct VasyanStreamResolver {
    api: VasyanApi,
    resolver: StreamResolver,
}

#[uniffi::export]
impl VasyanStreamResolver {
    #[uniffi::constructor]
    pub fn new(base_url: String) -> Arc<Self> {
        let _ = runtime();
        Arc::new(Self {
            api: VasyanApi::with_base_url(base_url, None),
            resolver: StreamResolver::new(),
        })
    }

    pub fn resolve_track(
        &self,
        track_id: String,
        title: String,
        artist: String,
        duration_ms: u64,
        has_platform_priority: bool,
        preferred_platform: String,
        verify_stream: bool,
    ) -> Result<FfiResolvedStream, FfiError> {
        let track = Track {
            id: track_id,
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
            duration_ms,
            cover: None,
        };
        let priority = PlatformPriority::from_str_opt(has_platform_priority, &preferred_platform);
        let resolved = runtime()
            .block_on(self.resolver.resolve(&self.api, &track, priority, verify_stream))
            .map_err(FfiError::from)?;
        Ok(FfiResolvedStream {
            url: resolved.url,
            is_hls: resolved.is_hls,
            source: resolved.source,
            loudness_db: resolved.loudness_db,
        })
    }

    pub fn get_cached(&self, track_id: String) -> Option<FfiResolvedStream> {
        self.resolver.get_cached(&track_id).map(|r| FfiResolvedStream {
            url: r.url,
            is_hls: r.is_hls,
            source: r.source,
            loudness_db: r.loudness_db,
        })
    }

    pub fn invalidate(&self, track_id: String) {
        self.resolver.invalidate(&track_id);
    }

    pub fn clear_cache(&self) {
        self.resolver.clear_cache();
    }

    pub fn mark_prefer_relay(&self) {
        self.resolver.mark_prefer_relay();
    }
}

#[derive(Debug, Clone, Copy, uniffi::Enum)]
pub enum FfiRepeatMode {
    Off,
    All,
    One,
}

impl From<FfiRepeatMode> for RepeatMode {
    fn from(m: FfiRepeatMode) -> Self {
        match m {
            FfiRepeatMode::Off => RepeatMode::Off,
            FfiRepeatMode::All => RepeatMode::All,
            FfiRepeatMode::One => RepeatMode::One,
        }
    }
}

impl From<RepeatMode> for FfiRepeatMode {
    fn from(m: RepeatMode) -> Self {
        match m {
            RepeatMode::Off => FfiRepeatMode::Off,
            RepeatMode::All => FfiRepeatMode::All,
            RepeatMode::One => FfiRepeatMode::One,
        }
    }
}

/// Cross-platform queue, shuffle/repeat, and "My Wave" state machine.
#[derive(uniffi::Object)]
pub struct VasyanPlaybackCore {
    inner: Mutex<PlaybackCore>,
}

#[uniffi::export]
impl VasyanPlaybackCore {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(PlaybackCore::new()),
        })
    }

    pub fn set_queue_json(
        &self,
        tracks_json: String,
        start_index: u32,
    ) -> Result<Option<String>, FfiError> {
        let tracks: Vec<Track> =
            serde_json::from_str(&tracks_json).map_err(|e| FfiError::from(e.to_string()))?;
        let mut guard = self.inner.lock().map_err(|e| FfiError::from(e.to_string()))?;
        let current = guard.set_queue(tracks, start_index as usize);
        Ok(current.and_then(|t| serde_json::to_string(&t).ok()))
    }

    pub fn play_index_json(&self, index: u32) -> Option<String> {
        let mut guard = self.inner.lock().ok()?;
        guard
            .play_index(index as usize)
            .and_then(|t| serde_json::to_string(&t).ok())
    }

    pub fn current_track_json(&self) -> Option<String> {
        let guard = self.inner.lock().ok()?;
        guard
            .current_track()
            .and_then(|t| serde_json::to_string(&t).ok())
    }

    pub fn next_track_json(&self, manual: bool) -> Option<String> {
        let mut guard = self.inner.lock().ok()?;
        guard
            .next_track(manual)
            .and_then(|t| serde_json::to_string(&t).ok())
    }

    pub fn prev_track_json(&self) -> Option<String> {
        let mut guard = self.inner.lock().ok()?;
        guard
            .prev_track()
            .and_then(|t| serde_json::to_string(&t).ok())
    }

    pub fn toggle_shuffle(&self) -> bool {
        self.inner
            .lock()
            .map(|mut g| g.toggle_shuffle())
            .unwrap_or(false)
    }

    pub fn set_repeat_mode(&self, mode: FfiRepeatMode) {
        if let Ok(mut g) = self.inner.lock() {
            g.set_repeat_mode(mode.into());
        }
    }

    pub fn cycle_repeat_mode(&self) -> FfiRepeatMode {
        self.inner
            .lock()
            .map(|mut g| g.cycle_repeat_mode().into())
            .unwrap_or(FfiRepeatMode::Off)
    }

    pub fn add_to_queue_json(&self, track_json: String) -> Result<(), FfiError> {
        let track: Track =
            serde_json::from_str(&track_json).map_err(|e| FfiError::from(e.to_string()))?;
        let mut guard = self.inner.lock().map_err(|e| FfiError::from(e.to_string()))?;
        guard.add_to_queue(track);
        Ok(())
    }

    pub fn play_next_json(&self, track_json: String) -> Result<(), FfiError> {
        let track: Track =
            serde_json::from_str(&track_json).map_err(|e| FfiError::from(e.to_string()))?;
        let mut guard = self.inner.lock().map_err(|e| FfiError::from(e.to_string()))?;
        guard.play_next(track);
        Ok(())
    }

    pub fn remove_at(&self, index: u32) {
        if let Ok(mut g) = self.inner.lock() {
            g.remove_at(index as usize);
        }
    }

    pub fn clear(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.clear();
        }
    }

    pub fn start_wave_json(
        &self,
        vibe: String,
        tracks_json: String,
    ) -> Result<Option<String>, FfiError> {
        let tracks: Vec<Track> =
            serde_json::from_str(&tracks_json).map_err(|e| FfiError::from(e.to_string()))?;
        let mut guard = self.inner.lock().map_err(|e| FfiError::from(e.to_string()))?;
        let first = guard.start_wave(vibe, tracks);
        Ok(first.and_then(|t| serde_json::to_string(&t).ok()))
    }

    pub fn append_wave_tracks_json(&self, tracks_json: String) -> Result<u32, FfiError> {
        let tracks: Vec<Track> =
            serde_json::from_str(&tracks_json).map_err(|e| FfiError::from(e.to_string()))?;
        let mut guard = self.inner.lock().map_err(|e| FfiError::from(e.to_string()))?;
        Ok(guard.append_wave_tracks(tracks) as u32)
    }

    pub fn needs_wave_refill(&self) -> bool {
        self.inner
            .lock()
            .map(|g| g.needs_wave_refill())
            .unwrap_or(false)
    }

    pub fn wave_exclude_ids(&self) -> Vec<String> {
        self.inner
            .lock()
            .map(|g| g.wave_exclude_ids())
            .unwrap_or_default()
    }

    pub fn snapshot_json(&self) -> String {
        self.inner
            .lock()
            .ok()
            .and_then(|g| serde_json::to_string(&g.snapshot()).ok())
            .unwrap_or_else(|| "{}".to_string())
    }
}

/// Cross-platform LAN Connect handle (UDP 45788 + WebSocket 45789) backed by `vasyan-core`.
#[derive(uniffi::Object)]
pub struct VasyanLanConnect {
    handle: LanConnectHandle,
    events: Arc<Mutex<VecDeque<String>>>,
}

#[uniffi::export]
impl VasyanLanConnect {
    #[uniffi::constructor]
    pub fn start(user_id: Option<String>) -> Arc<Self> {
        let rt = runtime();
        let events: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::new()));
        let events_bg = Arc::clone(&events);
        let (handle, mut rx) = LanConnectHandle::start(rt.handle(), user_id);
        rt.spawn(async move {
            while let Some(ev) = rx.recv().await {
                if let Ok(json_str) = serde_json::to_string(&ev) {
                    if let Ok(mut q) = events_bg.lock() {
                        if q.len() >= 128 {
                            q.pop_front();
                        }
                        q.push_back(json_str);
                    }
                }
            }
        });
        Arc::new(Self { handle, events })
    }

    pub fn device_id(&self) -> String {
        self.handle.device_id().to_string()
    }

    pub fn device_name(&self) -> String {
        self.handle.device_name().to_string()
    }

    pub fn set_user_id(&self, user_id: Option<String>) {
        self.handle.set_user_id(user_id);
    }

    pub fn send_state_json(&self, state_json: String) -> Result<(), FfiError> {
        let payload: LanPlaybackStatePayload =
            serde_json::from_str(&state_json).map_err(|e| FfiError::from(e.to_string()))?;
        self.handle.send_desktop_state(payload);
        Ok(())
    }

    pub fn send_command_json(&self, command_json: String) -> Result<(), FfiError> {
        let cmd: LanCommandPayload =
            serde_json::from_str(&command_json).map_err(|e| FfiError::from(e.to_string()))?;
        self.handle.send_command(cmd);
        Ok(())
    }

    pub fn poll_events_json(&self) -> Vec<String> {
        self.events
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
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

#[derive(uniffi::Record)]
pub struct FfiYandexAccountStatus {
    pub login: String,
    pub has_plus: bool,
}

/// Returns true if a Yandex Music OAuth token is persisted on disk.
#[uniffi::export]
pub fn yandex_music_is_connected() -> bool {
    vasyan_core::yandex_music::is_connected()
}

/// Returns the saved Yandex Music account label and Plus status, if configured.
#[uniffi::export]
pub fn yandex_music_saved_account() -> Option<FfiYandexAccountStatus> {
    vasyan_core::yandex_music::saved_account_status().map(|s| FfiYandexAccountStatus {
        login: s.login,
        has_plus: s.has_plus,
    })
}

/// Validates and stores a Yandex Music OAuth token (or redirect URL containing `access_token=`).
#[uniffi::export]
pub fn yandex_music_connect_token(raw_token: String) -> Result<FfiYandexAccountStatus, FfiError> {
    let status = runtime()
        .block_on(vasyan_core::yandex_music::verify_and_save_token(
            http_client(),
            &raw_token,
        ))
        .map_err(FfiError::from)?;
    Ok(FfiYandexAccountStatus {
        login: status.login,
        has_plus: status.has_plus,
    })
}

/// Clears the persisted Yandex Music OAuth token.
#[uniffi::export]
pub fn yandex_music_disconnect() {
    vasyan_core::yandex_music::disconnect();
}

/// Resolves a single track directly via Yandex Music (preferring lossless `flac-mp4`).
#[uniffi::export]
pub fn yandex_music_resolve_track(
    track_id: String,
    title: String,
    artist: String,
    duration_ms: u64,
) -> Result<FfiResolvedStream, FfiError> {
    let track = Track {
        id: track_id,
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
        duration_ms,
        cover: None,
    };
    let resolved = runtime()
        .block_on(vasyan_core::yandex_music::resolve_track(
            http_client(),
            &track,
        ))
        .map_err(FfiError::from)?;
    Ok(FfiResolvedStream {
        url: resolved.url,
        is_hls: resolved.is_hls,
        source: resolved.source,
        loudness_db: resolved.loudness_db,
    })
}

#[derive(uniffi::Record)]
pub struct FfiUsbUac2DeviceInfo {
    pub control_iface: u8,
    pub streaming_iface: u8,
    pub clock_id: u8,
    pub has_hardware_volume: bool,
    pub supported_rates: Vec<u32>,
    pub max_bit_depth: u8,
}

#[derive(uniffi::Record)]
pub struct FfiUsbUac2Status {
    pub is_open: bool,
    pub is_playing: bool,
    pub is_paused: bool,
    pub is_ended: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub bit_depth: u8,
    pub subslot_size: u8,
    pub has_hardware_volume: bool,
    pub volume: f32,
    pub error: Option<String>,
}

impl From<vasyan_core::usb_uac2::UsbUac2Status> for FfiUsbUac2Status {
    fn from(s: vasyan_core::usb_uac2::UsbUac2Status) -> Self {
        Self {
            is_open: s.is_open,
            is_playing: s.is_playing,
            is_paused: s.is_paused,
            is_ended: s.is_ended,
            position_ms: s.position_ms,
            duration_ms: s.duration_ms,
            sample_rate: s.sample_rate,
            bit_depth: s.bit_depth,
            subslot_size: s.subslot_size,
            has_hardware_volume: s.has_hardware_volume,
            volume: s.volume,
            error: s.error,
        }
    }
}

/// Direct userspace USB Audio Class 2.0 (UAC2) engine backed by Android `usbdevfs` + Symphonia.
#[derive(uniffi::Object)]
pub struct VasyanUsbAudioEngine {
    engine: vasyan_core::usb_uac2::UsbUac2Engine,
    cache_dir: PathBuf,
}

#[uniffi::export]
impl VasyanUsbAudioEngine {
    #[uniffi::constructor]
    pub fn new(cache_dir: String) -> Arc<Self> {
        Arc::new(Self {
            engine: vasyan_core::usb_uac2::UsbUac2Engine::new(),
            cache_dir: PathBuf::from(cache_dir),
        })
    }

    pub fn open(
        &self,
        fd: i32,
        raw_descriptors: Vec<u8>,
    ) -> Result<FfiUsbUac2DeviceInfo, FfiError> {
        let info = self
            .engine
            .open(fd, &raw_descriptors)
            .map_err(FfiError::from)?;
        Ok(FfiUsbUac2DeviceInfo {
            control_iface: info.control_iface,
            streaming_iface: info.streaming_iface,
            clock_id: info.clock_id,
            has_hardware_volume: info.has_hardware_volume,
            supported_rates: info.supported_rates,
            max_bit_depth: info.max_bit_depth,
        })
    }

    pub fn play_source(
        &self,
        url_or_path: String,
        is_hls: bool,
        start_ms: u64,
        volume: f32,
    ) -> Result<FfiUsbUac2Status, FfiError> {
        let status = self
            .engine
            .play_url(
                http_client(),
                &url_or_path,
                is_hls,
                &self.cache_dir,
                start_ms,
                volume,
            )
            .map_err(FfiError::from)?;
        Ok(status.into())
    }

    pub fn set_capture_wav_enabled(&self, enabled: bool) -> Option<String> {
        if enabled {
            let _ = std::fs::create_dir_all(&self.cache_dir);
            let p = self.cache_dir.join("uac2_usb_tap.wav");
            let out = p.to_string_lossy().into_owned();
            self.engine.set_capture_wav_path(Some(p));
            Some(out)
        } else {
            self.engine.set_capture_wav_path(None);
            None
        }
    }

    pub fn pause(&self) {
        self.engine.pause();
    }

    pub fn resume(&self) -> Result<(), FfiError> {
        self.engine.resume().map_err(FfiError::from)
    }

    pub fn seek_ms(&self, ms: u64) -> Result<(), FfiError> {
        self.engine.seek_ms(ms).map_err(FfiError::from)
    }

    pub fn set_volume(&self, volume: f32) {
        self.engine.set_volume(volume);
    }

    pub fn stop(&self) {
        self.engine.stop();
    }

    pub fn close_device(&self) {
        self.engine.close();
    }

    pub fn status(&self) -> FfiUsbUac2Status {
        self.engine.status().into()
    }
}
