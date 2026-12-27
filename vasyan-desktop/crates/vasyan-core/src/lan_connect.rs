use crate::logger;
use crate::models::{AuthSession, Cover, Track, TrackArtist};
use crate::storage;
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

pub const LAN_DISCOVERY_PORT: u16 = 45788;
pub const LAN_WS_PORT: u16 = 45789;
pub const LAN_DISCOVER_PROBE: &str = "VASYAN_DISCOVER";
pub const LAN_WS_CLOSE_USER_MISMATCH: u16 = 4001;
pub const LOCAL_CLAIM_GRACE_MS: u64 = 2500;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LanTrackPayload {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<TrackArtist>,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub duration_ms: u64,
}

impl From<&Track> for LanTrackPayload {
    fn from(track: &Track) -> Self {
        Self {
            id: track.id.clone(),
            title: track.title.clone(),
            artist: track.artist_names(),
            artists: track.artists.clone(),
            cover_url: track
                .cover
                .as_ref()
                .and_then(|c| c.url.clone())
                .unwrap_or_default(),
            duration_ms: track.duration_ms,
        }
    }
}

impl LanTrackPayload {
    pub fn into_track(self) -> Track {
        let artists = if !self.artists.is_empty() {
            self.artists
        } else if self.artist.trim().is_empty() {
            Vec::new()
        } else {
            self.artist
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|name| TrackArtist {
                    id: None,
                    name: name.to_string(),
                })
                .collect()
        };
        let cover = if self.cover_url.trim().is_empty() {
            None
        } else {
            Some(Cover {
                url: Some(self.cover_url),
                width: 0,
                height: 0,
                fallback_url: None,
            })
        };
        Track {
            id: self.id,
            title: self.title,
            artists,
            album: None,
            duration_ms: self.duration_ms,
            cover,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPlaybackStatePayload {
    pub handoff_id: Option<String>,
    pub is_playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_slave: Option<bool>,
    pub updated_at: u64,
    pub track: Option<LanTrackPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanRemoteState {
    pub handoff_id: Option<String>,
    #[serde(default)]
    pub supports_queue_handoff: bool,
    #[serde(default)]
    pub supports_handoff_ack: bool,
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub is_playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: Option<f32>,
    pub is_slave: Option<bool>,
    pub updated_at: u64,
    pub track: Option<LanTrackPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPeerInfo {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub connected_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LanCommandAction {
    Play,
    Pause,
    Toggle,
    Next,
    Prev,
    Seek,
    Handoff,
    RequestHandoff,
    SetVolume,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanCommandPayload {
    pub handoff_id: Option<String>,
    pub action: LanCommandAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<LanTrackPayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue: Option<Vec<LanTrackPayload>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shuffle: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_device_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanRemoteCommand {
    pub handoff_id: Option<String>,
    pub action: LanCommandAction,
    pub position_ms: Option<u64>,
    pub volume: Option<f32>,
    pub track: Option<LanTrackPayload>,
    pub queue: Option<Vec<LanTrackPayload>>,
    pub start_index: Option<usize>,
    pub shuffle: Option<bool>,
    pub from_device_id: String,
    pub from_device_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum LanConnectEvent {
    PeersChanged(Vec<LanPeerInfo>),
    RemoteState(LanRemoteState),
    RemoteStateCleared { device_id: String },
    Command(LanRemoteCommand),
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn extract_user_id_from_session(session: &AuthSession) -> Option<String> {
    if let Some(user) = &session.user {
        if !user.id.trim().is_empty() {
            return Some(user.id.clone());
        }
    }
    let token = session.access_token.trim();
    if token.is_empty() {
        return None;
    }
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    let payload_b64 = parts[1].trim_end_matches('=');
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload_b64)
        .ok()?;
    let val: Value = serde_json::from_slice(&decoded).ok()?;
    for key in ["sub", "userId", "id"] {
        if let Some(s) = val.get(key).and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdFile {
    device_id: String,
}

fn load_or_create_device_id() -> String {
    let dir = storage::app_data_dir();
    let path = dir.join("lan-connect-device.json");
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<DeviceIdFile>(&raw) {
            if !parsed.device_id.trim().is_empty() {
                return parsed.device_id;
            }
        }
    }
    let device_id = Uuid::new_v4().to_string();
    if std::fs::create_dir_all(&dir).is_ok() {
        if let Ok(json) = serde_json::to_string(&DeviceIdFile {
            device_id: device_id.clone(),
        }) {
            let _ = std::fs::write(&path, json);
        }
    }
    device_id
}

fn local_device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "vasyan Desktop".to_string())
}

struct AuthenticatedPeer {
    tx: mpsc::UnboundedSender<Message>,
    device_id: String,
    device_name: String,
    platform: String,
    connected_at: u64,
}

#[cfg(target_os = "macos")]
mod bonjour {
    use std::ffi::{c_char, c_void};
    use std::ptr::{null, null_mut};

    // dns_sd.h, provided by macOS. No TXT data, account ID or callback.
    // macOS exports these symbols through libSystem, already linked by Rust.
    extern "C" {
        fn DNSServiceRegister(
            service: *mut *mut c_void, flags: u32, interface: u32,
            name: *const c_char, kind: *const c_char, domain: *const c_char,
            host: *const c_char, port: u16, length: u16, txt: *const c_void,
            callback: Option<unsafe extern "C" fn(*mut c_void, u32, i32, *const c_char,
                *const c_char, *const c_char, *mut c_void)>, context: *mut c_void,
        ) -> i32;
        fn DNSServiceRefDeallocate(service: *mut c_void);
    }

    pub(super) struct Registration(*mut c_void);
    // One owner under SharedState's mutex. No callbacks or run loop.
    unsafe impl Send for Registration {}

    impl Registration {
        pub(super) fn publish() -> Option<Self> {
            let mut handle = null_mut();
            // SAFETY: static C strings and a valid out parameter. No callback.
            let code = unsafe {
                DNSServiceRegister(&mut handle, 0, 0, c"Vasyan".as_ptr(), c"_vasyan._tcp".as_ptr(),
                    c"local.".as_ptr(), null(), super::LAN_WS_PORT.to_be(), 0, null(), None, null_mut())
            };
            if code != 0 || handle.is_null() {
                super::logger::log("LAN", format!("Bonjour registration failed: {code}"));
                return None;
            }
            super::logger::log("LAN", "Bonjour registered _vasyan._tcp".to_string());
            Some(Self(handle))
        }
    }

    impl Drop for Registration {
        fn drop(&mut self) {
            // SAFETY: only constructed for a successful, non-null registration.
            unsafe { DNSServiceRefDeallocate(self.0) };
        }
    }
}

struct SharedState {
    #[cfg(target_os = "macos")]
    ws_ready: bool,
    #[cfg(target_os = "macos")]
    bonjour: Option<bonjour::Registration>,
    device_id: String,
    device_name: String,
    user_id: Option<String>,
    peers: HashMap<u64, AuthenticatedPeer>,
    remote_states: HashMap<String, LanRemoteState>,
    last_desktop_state: Option<LanPlaybackStatePayload>,
    event_tx: mpsc::UnboundedSender<LanConnectEvent>,
    udp_beacon_tx: Option<mpsc::UnboundedSender<String>>,
}

impl SharedState {
    #[cfg(target_os = "macos")]
    fn sync_bonjour(&mut self) {
        if !self.ws_ready || self.user_id.is_none() {
            self.bonjour = None;
        } else if self.bonjour.is_none() {
            self.bonjour = bonjour::Registration::publish();
        }
    }

    fn list_peers(&self) -> Vec<LanPeerInfo> {
        self.peers
            .values()
            .map(|p| LanPeerInfo {
                device_id: p.device_id.clone(),
                device_name: p.device_name.clone(),
                platform: p.platform.clone(),
                connected_at: p.connected_at,
            })
            .collect()
    }

    fn build_beacon_json(&self) -> Option<String> {
        let user_id = self.user_id.as_ref()?;
        Some(
            json!({
                "type": "vasyan-connect-beacon",
                "deviceId": self.device_id,
                "deviceName": self.device_name,
                "userId": user_id,
                "wsPort": LAN_WS_PORT,
            })
            .to_string(),
        )
    }

    fn build_state_json(&self, state: &LanPlaybackStatePayload) -> String {
        let mut obj = json!({
            "type": "state",
            "deviceId": self.device_id,
            "deviceName": self.device_name,
            "platform": "desktop",
            "supportsQueueHandoff": true,
            "supportsHandoffAck": true,
            "handoffId": state.handoff_id,
            "isPlaying": state.is_playing,
            "positionMs": state.position_ms,
            "durationMs": state.duration_ms,
            "updatedAt": state.updated_at,
            "track": state.track,
        });
        if let Some(vol) = state.volume {
            obj["volume"] = json!(vol.clamp(0.0, 1.0));
        }
        if let Some(is_slave) = state.is_slave {
            obj["isSlave"] = json!(is_slave);
        }
        obj.to_string()
    }

    fn emit_peers(&self) {
        let _ = self
            .event_tx
            .send(LanConnectEvent::PeersChanged(self.list_peers()));
    }
}

#[derive(Clone)]
pub struct LanConnectHandle {
    shared: Arc<Mutex<SharedState>>,
    device_id: String,
    device_name: String,
}

impl LanConnectHandle {
    pub fn start(
        rt: &tokio::runtime::Handle,
        initial_user_id: Option<String>,
    ) -> (Self, mpsc::UnboundedReceiver<LanConnectEvent>) {
        let device_id = load_or_create_device_id();
        let device_name = local_device_name();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let (udp_beacon_tx, mut udp_beacon_rx) = mpsc::unbounded_channel::<String>();

        let normalized_user = initial_user_id.filter(|s| !s.trim().is_empty());

        let shared = Arc::new(Mutex::new(SharedState {
            #[cfg(target_os = "macos")]
            ws_ready: false,
            #[cfg(target_os = "macos")]
            bonjour: None,
            device_id: device_id.clone(),
            device_name: device_name.clone(),
            user_id: normalized_user,
            peers: HashMap::new(),
            remote_states: HashMap::new(),
            last_desktop_state: None,
            event_tx,
            udp_beacon_tx: Some(udp_beacon_tx),
        }));

        // Spawn UDP discovery responder (0.0.0.0:45788)
        let udp_shared = Arc::clone(&shared);
        rt.spawn(async move {
            let bind_addr = format!("0.0.0.0:{LAN_DISCOVERY_PORT}");
            let socket = match UdpSocket::bind(&bind_addr).await {
                Ok(s) => s,
                Err(e) => {
                    logger::log(
                        "LAN",
                        format!("UDP discovery bind {bind_addr} failed: {e}"),
                    );
                    return;
                }
            };
            let _ = socket.set_broadcast(true);
            logger::log("LAN", format!("UDP discovery listening on {bind_addr}"));

            // Initial beacon if already logged in
            let initial_beacon = udp_shared
                .lock()
                .ok()
                .and_then(|s| s.build_beacon_json());
            if let Some(payload) = initial_beacon {
                let _ = socket
                    .send_to(
                        payload.as_bytes(),
                        format!("255.255.255.255:{LAN_DISCOVERY_PORT}"),
                    )
                    .await;
            }

            let mut buf = [0u8; 1024];
            loop {
                tokio::select! {
                    recv_res = socket.recv_from(&mut buf) => {
                        let Ok((len, addr)) = recv_res else { continue };
                        let text = String::from_utf8_lossy(&buf[..len]);
                        if text.trim() != LAN_DISCOVER_PROBE {
                            continue;
                        }
                        let beacon = udp_shared
                            .lock()
                            .ok()
                            .and_then(|s| s.build_beacon_json());
                        if let Some(payload) = beacon {
                            if let Err(e) = socket.send_to(payload.as_bytes(), addr).await {
                                logger::log("LAN", format!("UDP reply error to {addr}: {e}"));
                            }
                        }
                    }
                    Some(beacon_payload) = udp_beacon_rx.recv() => {
                        let _ = socket
                            .send_to(
                                beacon_payload.as_bytes(),
                                format!("255.255.255.255:{LAN_DISCOVERY_PORT}"),
                            )
                            .await;
                    }
                }
            }
        });

        // Spawn WebSocket server (0.0.0.0:45789)
        let ws_shared = Arc::clone(&shared);
        rt.spawn(async move {
            let bind_addr = format!("0.0.0.0:{LAN_WS_PORT}");
            let listener = match TcpListener::bind(&bind_addr).await {
                Ok(l) => l,
                Err(e) => {
                    logger::log("LAN", format!("WS bind {bind_addr} failed: {e}"));
                    return;
                }
            };
            logger::log("LAN", format!("WebSocket server listening on {bind_addr}"));
            #[cfg(target_os = "macos")]
            if let Ok(mut state) = ws_shared.lock() {
                state.ws_ready = true;
                state.sync_bonjour();
            }
            let next_conn_id = Arc::new(AtomicU64::new(1));

            loop {
                let Ok((stream, addr)) = listener.accept().await else {
                    continue;
                };
                let conn_id = next_conn_id.fetch_add(1, Ordering::Relaxed);
                let peer_shared = Arc::clone(&ws_shared);
                tokio::spawn(async move {
                    handle_ws_connection(stream, addr.to_string(), conn_id, peer_shared).await;
                });
            }
        });

        (
            Self {
                shared,
                device_id,
                device_name,
            },
            event_rx,
        )
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    pub fn set_user_id(&self, next_user_id: Option<String>) {
        let normalized = next_user_id.filter(|s| !s.trim().is_empty());
        let Ok(mut state) = self.shared.lock() else {
            return;
        };
        if state.user_id == normalized {
            return;
        }
        let had_prev = state.user_id.is_some();
        state.user_id = normalized.clone();
        #[cfg(target_os = "macos")]
        state.sync_bonjour();

        if had_prev {
            let mut cleared: HashSet<String> = state.remote_states.keys().cloned().collect();
            for peer in state.peers.values() {
                cleared.insert(peer.device_id.clone());
                let reason = if normalized.is_some() {
                    "Account switched"
                } else {
                    "Signed out"
                };
                let _ = peer.tx.send(Message::Close(Some(CloseFrame {
                    code: CloseCode::Library(LAN_WS_CLOSE_USER_MISMATCH),
                    reason: Cow::Borrowed(reason),
                })));
            }
            state.peers.clear();
            state.remote_states.clear();
            state.emit_peers();
            for device_id in cleared {
                let _ = state
                    .event_tx
                    .send(LanConnectEvent::RemoteStateCleared { device_id });
            }
        }

        if let Some(beacon) = state.build_beacon_json() {
            if let Some(tx) = &state.udp_beacon_tx {
                let _ = tx.send(beacon);
            }
        }
    }

    pub fn send_desktop_state(&self, payload: LanPlaybackStatePayload) {
        let Ok(mut state) = self.shared.lock() else {
            return;
        };
        state.last_desktop_state = Some(payload.clone());
        if state.user_id.is_none() || state.peers.is_empty() {
            return;
        }
        let msg = state.build_state_json(&payload);
        for peer in state.peers.values() {
            let _ = peer.tx.send(Message::Text(msg.clone()));
        }
    }

    pub fn send_command(&self, cmd: LanCommandPayload) {
        let Ok(state) = self.shared.lock() else {
            return;
        };
        if state.user_id.is_none() || state.peers.is_empty() {
            return;
        }
        let mut obj = json!({
            "type": "command",
            "fromDeviceId": state.device_id,
            "fromDeviceName": state.device_name,
            "action": cmd.action,
        });
        if let Some(id) = cmd.handoff_id { obj["handoffId"] = json!(id); }
        if let Some(pos) = cmd.position_ms {
            obj["positionMs"] = json!(pos);
        }
        if let Some(vol) = cmd.volume {
            if vol.is_finite() {
                obj["volume"] = json!(vol.clamp(0.0, 1.0));
            }
        }
        if let Some(track) = &cmd.track {
            obj["track"] = json!(track);
        }
        if let Some(queue) = &cmd.queue {
            obj["queue"] = json!(queue);
        }
        if let Some(idx) = cmd.start_index {
            obj["startIndex"] = json!(idx);
        }
        if let Some(shuffle) = cmd.shuffle {
            obj["shuffle"] = json!(shuffle);
        }
        let msg = obj.to_string();
        let target = cmd
            .target_device_id
            .as_deref()
            .filter(|s| !s.trim().is_empty());

        for peer in state.peers.values() {
            if let Some(t) = target {
                if peer.device_id != t {
                    continue;
                }
            }
            let _ = peer.tx.send(Message::Text(msg.clone()));
        }
    }
}

async fn handle_ws_connection(
    stream: tokio::net::TcpStream,
    addr: String,
    conn_id: u64,
    shared: Arc<Mutex<SharedState>>,
) {
    let ws_stream = match tokio_tungstenite::accept_async(stream).await {
        Ok(ws) => ws,
        Err(e) => {
            logger::log("LAN", format!("WS handshake failed from {addr}: {e}"));
            return;
        }
    };

    let (mut ws_sink, mut ws_source) = ws_stream.split();
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Message>();

    let writer = tokio::spawn(async move {
        while let Some(msg) = out_rx.recv().await {
            let is_close = matches!(msg, Message::Close(_));
            if ws_sink.send(msg).await.is_err() {
                break;
            }
            if is_close {
                break;
            }
        }
    });

    // Enforce 5s hello handshake timeout
    let mut authenticated = false;
    let handshake_deadline = tokio::time::sleep(Duration::from_secs(5));
    tokio::pin!(handshake_deadline);

    loop {
        let next_msg = if !authenticated {
            tokio::select! {
                _ = &mut handshake_deadline => {
                    let _ = out_tx.send(Message::Close(Some(CloseFrame {
                        code: CloseCode::Library(4000),
                        reason: Cow::Borrowed("Hello timeout"),
                    })));
                    break;
                }
                msg = ws_source.next() => msg,
            }
        } else {
            ws_source.next().await
        };

        let Some(Ok(msg)) = next_msg else {
            break;
        };

        let text = match msg {
            Message::Text(t) => t,
            Message::Binary(b) => match String::from_utf8(b) {
                Ok(t) => t,
                Err(_) => continue,
            },
            Message::Ping(p) => {
                let _ = out_tx.send(Message::Pong(p));
                continue;
            }
            Message::Close(_) => break,
            _ => continue,
        };

        let Ok(parsed) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(msg_type) = parsed.get("type").and_then(|v| v.as_str()) else {
            continue;
        };

        if msg_type == "hello" {
            let peer_user_id = parsed.get("userId").and_then(|v| v.as_str());
            let mut state = match shared.lock() {
                Ok(s) => s,
                Err(_) => break,
            };
            let matched = match (&state.user_id, peer_user_id) {
                (Some(expected), Some(actual)) => expected == actual,
                _ => false,
            };
            if !matched {
                let _ = out_tx.send(Message::Close(Some(CloseFrame {
                    code: CloseCode::Library(LAN_WS_CLOSE_USER_MISMATCH),
                    reason: Cow::Borrowed("userId mismatch"),
                })));
                break;
            }

            let device_id = parsed
                .get("deviceId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let device_name = parsed
                .get("deviceName")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Android Device")
                .to_string();
            let platform = parsed
                .get("platform")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("android")
                .to_string();

            // If this socket re-authenticated with a different deviceId, clear previous state
            if let Some(prev) = state.peers.get(&conn_id) {
                if prev.device_id != device_id {
                    let old_id = prev.device_id.clone();
                    state.remote_states.remove(&old_id);
                    let _ = state
                        .event_tx
                        .send(LanConnectEvent::RemoteStateCleared { device_id: old_id });
                }
            }

            // Close any stale socket for the same deviceId
            let stale_ids: Vec<u64> = state
                .peers
                .iter()
                .filter(|(&id, p)| id != conn_id && p.device_id == device_id)
                .map(|(&id, _)| id)
                .collect();
            for stale_id in stale_ids {
                if let Some(stale) = state.peers.remove(&stale_id) {
                    let _ = stale.tx.send(Message::Close(Some(CloseFrame {
                        code: CloseCode::Normal,
                        reason: Cow::Borrowed("Replaced by new connection"),
                    })));
                }
            }

            state.peers.insert(
                conn_id,
                AuthenticatedPeer {
                    tx: out_tx.clone(),
                    device_id: device_id.clone(),
                    device_name: device_name.clone(),
                    platform,
                    connected_at: now_millis(),
                },
            );
            authenticated = true;

            let hello_reply = json!({
                "type": "hello",
                "deviceId": state.device_id,
                "deviceName": state.device_name,
                "platform": "desktop",
                "userId": state.user_id,
            })
            .to_string();
            let _ = out_tx.send(Message::Text(hello_reply));

            if let Some(last_state) = state.last_desktop_state.clone() {
                let state_msg = state.build_state_json(&last_state);
                let _ = out_tx.send(Message::Text(state_msg));
            }

            state.emit_peers();
            logger::log(
                "LAN",
                format!("Peer authenticated: {device_name} ({device_id}) from {addr}"),
            );
            continue;
        }

        if !authenticated {
            let _ = out_tx.send(Message::Close(Some(CloseFrame {
                code: CloseCode::Library(LAN_WS_CLOSE_USER_MISMATCH),
                reason: Cow::Borrowed("Not authenticated"),
            })));
            break;
        }

        if msg_type == "state" {
            let Ok(mut state) = shared.lock() else { break };
            let Some(peer) = state.peers.get(&conn_id) else {
                break;
            };
            let peer_device_id = peer.device_id.clone();
            let peer_device_name = parsed
                .get("deviceName")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| peer.device_name.clone());
            let peer_platform = parsed
                .get("platform")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| peer.platform.clone());

            let track = parsed.get("track").and_then(|v| {
                if v.is_null() {
                    None
                } else {
                    serde_json::from_value::<LanTrackPayload>(v.clone()).ok()
                }
            });

            let volume = parsed
                .get("volume")
                .and_then(|v| v.as_f64())
                .map(|v| (v as f32).clamp(0.0, 1.0));

            let remote = LanRemoteState {
                handoff_id: parsed.get("handoffId").and_then(|v| v.as_str()).filter(|s| !s.is_empty() && s.len() <= 64).map(str::to_owned),
                supports_handoff_ack: parsed.get("supportsHandoffAck").and_then(|v| v.as_bool()).unwrap_or(false),
                supports_queue_handoff: parsed.get("supportsQueueHandoff").and_then(|v| v.as_bool()).unwrap_or(false),
                device_id: peer_device_id.clone(),
                device_name: peer_device_name,
                platform: peer_platform,
                is_playing: parsed
                    .get("isPlaying")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                position_ms: parsed
                    .get("positionMs")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0),
                duration_ms: parsed
                    .get("durationMs")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0),
                volume,
                is_slave: parsed.get("isSlave").and_then(|v| v.as_bool()),
                updated_at: parsed
                    .get("updatedAt")
                    .and_then(|v| v.as_u64())
                    .unwrap_or_else(now_millis),
                track,
            };
            state.remote_states.insert(peer_device_id, remote.clone());
            let _ = state.event_tx.send(LanConnectEvent::RemoteState(remote));
            continue;
        }

        if msg_type == "command" {
            let Some(action_val) = parsed.get("action") else {
                continue;
            };
            let Ok(action) = serde_json::from_value::<LanCommandAction>(action_val.clone()) else {
                continue;
            };
            let Ok(state) = shared.lock() else { break };
            let Some(peer) = state.peers.get(&conn_id) else {
                break;
            };
            let track = parsed
                .get("track")
                .and_then(|v| serde_json::from_value::<LanTrackPayload>(v.clone()).ok());
            let queue = parsed
                .get("queue")
                .and_then(|v| serde_json::from_value::<Vec<LanTrackPayload>>(v.clone()).ok());
            let cmd = LanRemoteCommand {
                handoff_id: parsed.get("handoffId").and_then(|v| v.as_str()).filter(|s| !s.is_empty() && s.len() <= 64).map(str::to_owned),
                action,
                position_ms: parsed.get("positionMs").and_then(|v| v.as_u64()),
                volume: parsed
                    .get("volume")
                    .and_then(|v| v.as_f64())
                    .map(|v| (v as f32).clamp(0.0, 1.0)),
                track,
                queue,
                start_index: parsed
                    .get("startIndex")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize),
                shuffle: parsed.get("shuffle").and_then(|v| v.as_bool()),
                from_device_id: peer.device_id.clone(),
                from_device_name: peer.device_name.clone(),
            };
            let _ = state.event_tx.send(LanConnectEvent::Command(cmd));
        }
    }

    // Cleanup on disconnect
    if let Ok(mut state) = shared.lock() {
        if let Some(peer) = state.peers.remove(&conn_id) {
            let device_id = peer.device_id;
            // Only clear remote_state if no newer connection took over the same device_id
            let still_connected = state.peers.values().any(|p| p.device_id == device_id);
            if !still_connected {
                state.remote_states.remove(&device_id);
                let _ = state
                    .event_tx
                    .send(LanConnectEvent::RemoteStateCleared { device_id });
            }
            state.emit_peers();
        }
    }
    drop(out_tx);
    let _ = writer.await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AuthUser;

    #[test]
    fn test_extract_user_id_from_session_and_jwt() {
        let with_user = AuthSession {
            access_token: "ignored".to_string(),
            refresh_token: String::new(),
            expires_at: 0,
            user: Some(AuthUser {
                id: "user-123".to_string(),
                email: String::new(),
                username: String::new(),
                display_name: String::new(),
            }),
        };
        assert_eq!(
            extract_user_id_from_session(&with_user).as_deref(),
            Some("user-123")
        );

        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(br#"{"sub":"jwt-user-456","exp":9999999999}"#);
        let jwt_only = AuthSession {
            access_token: format!("eyJhbGciOiJIUzI1NiJ9.{payload}.sig"),
            refresh_token: String::new(),
            expires_at: 0,
            user: None,
        };
        assert_eq!(
            extract_user_id_from_session(&jwt_only).as_deref(),
            Some("jwt-user-456")
        );
    }

    #[test]
    fn test_lan_protocol_serialization() {
        let cmd = LanCommandPayload {
            handoff_id: None,
            action: LanCommandAction::SetVolume,
            position_ms: Some(12_345),
            volume: Some(0.5),
            track: None,
            queue: None,
            start_index: None,
            shuffle: None,
            target_device_id: Some("dev-1".to_string()),
        };
        let v = serde_json::to_value(&cmd).unwrap();
        assert_eq!(v["action"], "setVolume");
        assert_eq!(v["positionMs"], 12_345);
        assert_eq!(v["targetDeviceId"], "dev-1");
        assert_eq!(LAN_DISCOVER_PROBE, "VASYAN_DISCOVER");
        assert_eq!(LAN_DISCOVERY_PORT, 45788);
        assert_eq!(LAN_WS_PORT, 45789);
    }
}
