use crate::logger;
use crate::models::ResolvedRelayStream;
use reqwest::Client;
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const VISITOR_SESSION_TTL: Duration = Duration::from_secs(5 * 3600 + 1800);
const VISITOR_FAILURE_COOLDOWN: Duration = Duration::from_secs(60);
const VISITOR_FETCH_TIMEOUT: Duration = Duration::from_secs(4);
const INNERTUBE_TIMEOUT: Duration = Duration::from_secs(8);
const INNERTUBE_CONNECT_RACE_TIMEOUT: Duration = Duration::from_secs(4);
// TVHTML5 (OAuth) temporarily disabled: YouTube returns UNPLAYABLE ("The page needs to be reloaded.").
// const TVHTML5_UNPLAYABLE_COOLDOWN: Duration = Duration::from_secs(30 * 60);

#[derive(Default)]
struct VisitorState {
    value: Option<String>,
    expires_at: Option<Instant>,
    failed_at: Option<Instant>,
}

static VISITOR_STATE: OnceLock<Mutex<VisitorState>> = OnceLock::new();
// static TVHTML5_COOLDOWN_UNTIL: OnceLock<std::sync::Mutex<Option<Instant>>> = OnceLock::new();
static YT_IPV4_CLIENT: OnceLock<Client> = OnceLock::new();
static PREFER_YT_IPV4: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PREFERRED_PROFILE_IDX: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static VISITOR_HEALTHY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static VISITOR_GEN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
const PROFILE_HEDGE_DELAY: Duration = Duration::from_millis(700);

pub fn visitor_generation() -> u64 {
    VISITOR_GEN.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn is_visitor_healthy() -> bool {
    VISITOR_HEALTHY.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn mark_visitor_healthy() {
    VISITOR_HEALTHY.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn prefetch_visitor_data(client: &Client) {
    let client_clone = client.clone();
    tokio::spawn(async move {
        let _ = get_visitor_data(&client_clone).await;
    });
}

pub fn deprioritize_preferred_profile() {
    let cur = PREFERRED_PROFILE_IDX.load(std::sync::atomic::Ordering::Relaxed);
    let next = if cur == 0 {
        1 % PROFILES.len()
    } else {
        0
    };
    PREFERRED_PROFILE_IDX.store(next, std::sync::atomic::Ordering::Relaxed);
    logger::log(
        "yt",
        format!(
            "Switched sticky YT profile after HTTP 403: {} -> {}",
            PROFILES.get(cur).map(|p| p.client_name).unwrap_or("?"),
            PROFILES.get(next).map(|p| p.client_name).unwrap_or("?")
        ),
    );
}

/// Switches sticky YT profile only if `failed_url` belongs to the currently preferred profile,
/// preventing stale cached URLs from flipping away from a healthy sticky winner.
pub fn deprioritize_profile_for_url(failed_url: &str) {
    let cur = PREFERRED_PROFILE_IDX.load(std::sync::atomic::Ordering::Relaxed);
    let Some(profile) = PROFILES.get(cur) else {
        return;
    };
    let needle = format!("c={}", profile.client_name);
    let matches_cur = failed_url
        .split(['?', '&'])
        .any(|part| part == needle);
    if matches_cur {
        deprioritize_preferred_profile();
    } else {
        logger::log(
            "yt",
            format!(
                "Kept sticky YT profile {} (403 came from a stale non-preferred URL)",
                profile.client_name
            ),
        );
    }
}

fn ordered_profile_indices(preferred: usize, len: usize) -> Vec<usize> {
    let start = if preferred < len { preferred } else { 0 };
    let mut order = Vec::with_capacity(len);
    order.push(start);
    for idx in 0..len {
        if idx != start {
            order.push(idx);
        }
    }
    order
}

fn yt_ipv4_client() -> &'static Client {
    YT_IPV4_CLIENT.get_or_init(|| {
        #[allow(unused_mut)]
        let mut builder = Client::builder()
            .no_proxy()
            .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
            .connect_timeout(Duration::from_secs(3))
            .timeout(INNERTUBE_TIMEOUT)
            .tcp_keepalive(Duration::from_secs(30));
        #[cfg(target_os = "windows")]
        {
            builder = builder.use_native_tls();
        }
        builder.build().expect("Failed to build YouTube IPv4 HTTP client")
    })
}

// fn is_tvhtml5_cooled_down() -> bool {
//     let lock = TVHTML5_COOLDOWN_UNTIL.get_or_init(|| std::sync::Mutex::new(None));
//     lock.lock()
//         .ok()
//         .and_then(|g| *g)
//         .map(|until| Instant::now() < until)
//         .unwrap_or(false)
// }
//
// fn mark_tvhtml5_cooldown() {
//     let lock = TVHTML5_COOLDOWN_UNTIL.get_or_init(|| std::sync::Mutex::new(None));
//     if let Ok(mut guard) = lock.lock() {
//         *guard = Some(Instant::now() + TVHTML5_UNPLAYABLE_COOLDOWN);
//     }
// }

struct InnertubeProfile<'a> {
    client_name: &'a str,
    client_version: &'a str,
    client_id_header: &'a str,
    user_agent: &'a str,
    os_name: &'a str,
    os_version: &'a str,
    device_make: &'a str,
    device_model: &'a str,
    android_sdk_version: Option<u32>,
}

const PROFILES: &[InnertubeProfile<'static>] = &[
    InnertubeProfile {
        client_name: "VISIONOS",
        client_version: "1.02",
        client_id_header: "101",
        user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
        os_name: "visionOS",
        os_version: "26.5.23O471",
        device_make: "Apple",
        device_model: "RealityDevice17,1",
        android_sdk_version: None,
    },
    InnertubeProfile {
        client_name: "ANDROID_VR",
        client_version: "1.65.10",
        client_id_header: "28",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        os_name: "Android",
        os_version: "12L",
        device_make: "Oculus",
        device_model: "Quest 3",
        android_sdk_version: Some(32),
    },
    InnertubeProfile {
        client_name: "IOS",
        client_version: "20.10.4",
        client_id_header: "5",
        user_agent: "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        os_name: "iPhone",
        os_version: "18.3.2.22D82",
        device_make: "Apple",
        device_model: "iPhone16,2",
        android_sdk_version: None,
    },
];

pub(crate) fn normalize_video_id(raw: &str) -> Result<&str, String> {
    let trimmed = raw.strip_prefix("yt:").unwrap_or(raw);
    if trimmed.len() == 11
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Ok(trimmed)
    } else {
        Err(format!("Некорректный YouTube videoId: {raw}"))
    }
}

pub async fn resolve_youtube_audio(
    client: &Client,
    track_id: &str,
) -> Result<ResolvedRelayStream, String> {
    resolve_youtube_audio_with_options(client, track_id, true).await
}

pub async fn resolve_youtube_audio_with_options(
    client: &Client,
    track_id: &str,
    verify_stream: bool,
) -> Result<ResolvedRelayStream, String> {
    resolve_youtube_audio_with_probe(client, track_id, verify_stream, verify_stream).await
}

pub async fn resolve_youtube_audio_with_probe(
    client: &Client,
    track_id: &str,
    await_visitor: bool,
    verify_probe: bool,
) -> Result<ResolvedRelayStream, String> {
    let video_id = normalize_video_id(track_id)?;
    let visitor_data = if await_visitor {
        get_visitor_data(client).await
    } else {
        get_cached_visitor_data_or_prefetch(client).await
    };
    let mut failures = Vec::new();

    // TVHTML5 (OAuth) temporarily disabled: YouTube returns UNPLAYABLE ("The page needs to be reloaded.").
    // if !is_tvhtml5_cooled_down() {
    //     if let Some((access_token, tv_cfg)) = crate::youtube_auth::get_valid_access_token(client).await {
    //         let tv_profile = InnertubeProfile {
    //             client_name: "TVHTML5",
    //             client_version: &tv_cfg.client_version,
    //             client_id_header: "7",
    //             user_agent: crate::youtube_auth::TVHTML5_USER_AGENT,
    //             os_name: "Cobalt",
    //             os_version: "24.lts.2.1032425-gold",
    //             device_make: "Generic",
    //             device_model: "SmartTV",
    //             android_sdk_version: None,
    //         };
    //         match try_profile(
    //             client,
    //             video_id,
    //             &tv_profile,
    //             visitor_data.as_deref(),
    //             Some(access_token.as_str()),
    //             verify_stream,
    //         )
    //         .await
    //         {
    //             Ok(stream) => {
    //                 logger::log(
    //                     "yt",
    //                     format!(
    //                         "Resolved {video_id} via TVHTML5 (OAuth, loudness={:?})",
    //                         stream.loudness_db
    //                     ),
    //                 );
    //                 return Ok(stream);
    //             }
    //             Err(err) => {
    //                 logger::log("yt", format!("TVHTML5 (OAuth) failed for {video_id}: {err}"));
    //                 if err.contains("page needs to be reloaded") || err.contains("no longer supported") {
    //                     mark_tvhtml5_cooldown();
    //                 }
    //                 let is_network = err.starts_with("network:");
    //                 failures.push(format!("TVHTML5: {err}"));
    //                 if is_network {
    //                     return Err(format!("YouTube Innertube failed ({})", failures.join("; ")));
    //                 }
    //             }
    //         }
    //     }
    // }

    let preferred = PREFERRED_PROFILE_IDX.load(std::sync::atomic::Ordering::Relaxed);
    let order = ordered_profile_indices(preferred, PROFILES.len());
    let mut join_set: tokio::task::JoinSet<(usize, Result<ResolvedRelayStream, String>)> =
        tokio::task::JoinSet::new();

    let spawn_profile = |set: &mut tokio::task::JoinSet<(usize, Result<ResolvedRelayStream, String>)>,
                         idx: usize| {
        let profile = &PROFILES[idx];
        let client_clone = client.clone();
        let vid = video_id.to_string();
        let vd = visitor_data.clone();
        set.spawn(async move {
            let res = try_profile(
                &client_clone,
                &vid,
                profile,
                vd.as_deref(),
                None,
                verify_probe,
            )
            .await;
            (idx, res)
        });
    };

    // Start the sticky winning profile first to avoid multiplying requests on healthy networks.
    let mut spawned_rest = false;
    spawn_profile(&mut join_set, order[0]);
    let hedge_deadline = tokio::time::sleep(PROFILE_HEDGE_DELAY);
    tokio::pin!(hedge_deadline);

    loop {
        if !spawned_rest && order.len() > 1 {
            tokio::select! {
                res = join_set.join_next() => {
                    match res {
                        Some(Ok((idx, Ok(stream)))) => {
                            PREFERRED_PROFILE_IDX.store(idx, std::sync::atomic::Ordering::Relaxed);
                            logger::log(
                                "yt",
                                format!(
                                    "Resolved {video_id} via {} (loudness={:?})",
                                    PROFILES[idx].client_name, stream.loudness_db
                                ),
                            );
                            join_set.abort_all();
                            return Ok(stream);
                        }
                        Some(Ok((idx, Err(err)))) => {
                            logger::log(
                                "yt",
                                format!("{} failed for {video_id}: {err}", PROFILES[idx].client_name),
                            );
                            let is_network = err.starts_with("network:");
                            failures.push(format!("{}: {err}", PROFILES[idx].client_name));
                            if is_network {
                                join_set.abort_all();
                                return Err(format!("YouTube Innertube failed ({})", failures.join("; ")));
                            }
                            spawned_rest = true;
                            for &other_idx in &order[1..] {
                                spawn_profile(&mut join_set, other_idx);
                            }
                        }
                        Some(Err(join_err)) => {
                            failures.push(format!("task: {join_err}"));
                            spawned_rest = true;
                            for &other_idx in &order[1..] {
                                spawn_profile(&mut join_set, other_idx);
                            }
                        }
                        None => break,
                    }
                }
                _ = &mut hedge_deadline => {
                    spawned_rest = true;
                    for &other_idx in &order[1..] {
                        spawn_profile(&mut join_set, other_idx);
                    }
                }
            }
        } else {
            match join_set.join_next().await {
                Some(Ok((idx, Ok(stream)))) => {
                    PREFERRED_PROFILE_IDX.store(idx, std::sync::atomic::Ordering::Relaxed);
                    logger::log(
                        "yt",
                        format!(
                            "Resolved {video_id} via {} (loudness={:?})",
                            PROFILES[idx].client_name, stream.loudness_db
                        ),
                    );
                    join_set.abort_all();
                    return Ok(stream);
                }
                Some(Ok((idx, Err(err)))) => {
                    logger::log(
                        "yt",
                        format!("{} failed for {video_id}: {err}", PROFILES[idx].client_name),
                    );
                    let is_network = err.starts_with("network:");
                    failures.push(format!("{}: {err}", PROFILES[idx].client_name));
                    if is_network {
                        join_set.abort_all();
                        return Err(format!("YouTube Innertube failed ({})", failures.join("; ")));
                    }
                }
                Some(Err(join_err)) => {
                    failures.push(format!("task: {join_err}"));
                }
                None => break,
            }
        }
    }

    Err(format!("YouTube Innertube failed ({})", failures.join("; ")))
}

fn extract_visitor_data(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 23 <= bytes.len() {
        if bytes[i] == b'C' && bytes[i + 1] == b'g' && matches!(bytes[i + 2], b's'..=b'v') {
            let mut end = i + 3;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_' || bytes[end] == b'-')
            {
                end += 1;
            }
            if end - (i + 3) >= 20 {
                for _ in 0..2 {
                    if end + 3 <= bytes.len() && &bytes[end..end + 3] == b"%3D" {
                        end += 3;
                    } else if end < bytes.len() && bytes[end] == b'=' {
                        end += 1;
                    } else {
                        break;
                    }
                }
                return std::str::from_utf8(&bytes[i..end])
                    .ok()
                    .map(str::to_string);
            }
            i = end.max(i + 1);
            continue;
        }
        i += 1;
    }
    None
}

pub fn invalidate_visitor_data() {
    VISITOR_HEALTHY.store(false, std::sync::atomic::Ordering::Relaxed);
    VISITOR_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(mutex) = VISITOR_STATE.get() {
        if let Ok(mut state) = mutex.try_lock() {
            state.value = None;
            state.expires_at = None;
            state.failed_at = None;
        }
    }
    logger::log("yt", "Invalidated cached visitorData after HTTP 403");
}

async fn get_cached_visitor_data_or_prefetch(client: &Client) -> Option<String> {
    let mutex = VISITOR_STATE.get_or_init(|| Mutex::new(VisitorState::default()));
    let state = mutex.lock().await;
    let now = Instant::now();
    if let (Some(val), Some(exp)) = (&state.value, state.expires_at) {
        if exp > now {
            return Some(val.clone());
        }
    }
    let should_prefetch = state
        .failed_at
        .map(|f| now.duration_since(f) >= VISITOR_FAILURE_COOLDOWN)
        .unwrap_or(true);
    let existing = state.value.clone();
    drop(state);
    if should_prefetch {
        let client_clone = client.clone();
        tokio::spawn(async move {
            let _ = get_visitor_data(&client_clone).await;
        });
    }
    existing
}

async fn get_visitor_data(client: &Client) -> Option<String> {
    let mutex = VISITOR_STATE.get_or_init(|| Mutex::new(VisitorState::default()));
    let mut state = mutex.lock().await;
    let now = Instant::now();

    if let (Some(val), Some(exp)) = (&state.value, state.expires_at) {
        if exp > now {
            return Some(val.clone());
        }
    }
    if let Some(failed) = state.failed_at {
        if now.duration_since(failed) < VISITOR_FAILURE_COOLDOWN {
            return state.value.clone();
        }
    }

    let fetched = client
        .get("https://www.youtube.com/sw.js_data")
        .timeout(VISITOR_FETCH_TIMEOUT)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36",
        )
        .send()
        .await;

    match fetched {
        Ok(res) if res.status().is_success() => match res.text().await {
            Ok(body) => {
                if let Some(vd) = extract_visitor_data(&body) {
                    logger::log("yt", format!("Fetched visitorData ({}..)", &vd[..vd.len().min(16)]));
                    state.value = Some(vd.clone());
                    state.expires_at = Some(Instant::now() + VISITOR_SESSION_TTL);
                    state.failed_at = None;
                    return Some(vd);
                }
                state.failed_at = Some(Instant::now());
            }
            Err(_) => {
                state.failed_at = Some(Instant::now());
            }
        },
        Ok(_) | Err(_) => {
            state.failed_at = Some(Instant::now());
        }
    }

    state.value.clone()
}

fn format_reqwest_err(err: &reqwest::Error) -> String {
    let mut parts = vec![err.to_string()];
    let mut cur: Option<&(dyn std::error::Error + 'static)> = std::error::Error::source(err);
    while let Some(src) = cur {
        parts.push(src.to_string());
        cur = src.source();
    }
    parts.join(": ")
}

pub(crate) fn parse_clen_from_url(url: &str) -> Option<u64> {
    let (_, query) = url.split_once('?')?;
    for pair in query.split('&') {
        if let Some(val) = pair.strip_prefix("clen=") {
            if let Ok(n) = val.parse::<u64>() {
                if n > 0 {
                    return Some(n);
                }
            }
        }
    }
    None
}

pub(crate) fn url_with_range(url: &str, start: u64, end: u64) -> String {
    match url.split_once('?') {
        Some((base, query)) => {
            let mut out = String::with_capacity(url.len() + 24);
            out.push_str(base);
            out.push('?');
            let mut first = true;
            for pair in query.split('&') {
                if pair.is_empty() || pair.starts_with("range=") {
                    continue;
                }
                if !first {
                    out.push('&');
                }
                out.push_str(pair);
                first = false;
            }
            if !first {
                out.push('&');
            }
            out.push_str(&format!("range={start}-{end}"));
            out
        }
        None => format!("{url}?range={start}-{end}"),
    }
}

const PROBE_OFFSET: u64 = 1_048_576;
const PROBE_BYTES: u64 = 1024;

async fn assert_stream_reachable(
    client: &Client,
    url: &str,
    content_length: Option<u64>,
    user_agent: &str,
) -> Result<(), String> {
    let clen = content_length.unwrap_or(0);
    let (start, end) = if clen > PROBE_OFFSET {
        (PROBE_OFFSET, (PROBE_OFFSET + PROBE_BYTES).min(clen) - 1)
    } else if clen > 0 {
        (0, PROBE_BYTES.min(clen) - 1)
    } else {
        (0, 0)
    };
    let probe_url = url_with_range(url, start, end);
    let mut last_err = String::new();
    for attempt in 0..2 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        match client
            .get(&probe_url)
            .timeout(Duration::from_secs(4))
            .header("User-Agent", user_agent)
            .send()
            .await
        {
            Ok(res) => {
                let status = res.status();
                if status.is_success() {
                    return Ok(());
                }
                return Err(format!("stream url rejected with {}", status.as_u16()));
            }
            Err(e) => {
                last_err = format!("stream probe network: {}", format_reqwest_err(&e));
            }
        }
    }
    Err(last_err)
}

async fn try_profile(
    client: &Client,
    video_id: &str,
    profile: &InnertubeProfile<'_>,
    visitor_data: Option<&str>,
    auth_bearer: Option<&str>,
    verify_stream: bool,
) -> Result<ResolvedRelayStream, String> {
    let mut client_ctx = json!({
        "clientName": profile.client_name,
        "clientVersion": profile.client_version,
        "hl": "en",
        "gl": "US",
        "userAgent": profile.user_agent,
        "osName": profile.os_name,
        "osVersion": profile.os_version,
        "deviceMake": profile.device_make,
        "deviceModel": profile.device_model,
    });
    if let (Some(vd), Some(obj)) = (visitor_data, client_ctx.as_object_mut()) {
        obj.insert("visitorData".to_string(), json!(vd));
    }
    if let (Some(sdk), Some(obj)) = (profile.android_sdk_version, client_ctx.as_object_mut()) {
        obj.insert("androidSdkVersion".to_string(), json!(sdk));
    }

    let body = json!({
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
        "context": {
            "client": client_ctx,
        },
    });

    let send_once = |target_client: &Client| {
        let mut req = target_client
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .timeout(INNERTUBE_TIMEOUT)
            .header("Origin", "https://www.youtube.com")
            .header("X-Origin", "https://www.youtube.com")
            .header("X-YouTube-Client-Name", profile.client_id_header)
            .header("X-YouTube-Client-Version", profile.client_version)
            .header("User-Agent", profile.user_agent);
        if let Some(vd) = visitor_data {
            req = req.header("X-Goog-Visitor-Id", vd);
        }
        if let Some(token) = auth_bearer {
            req = req
                .header("Authorization", format!("Bearer {token}"))
                .header("Referer", "https://www.youtube.com/tv");
        }
        req.json(&body).send()
    };

    let prefer_v4 = PREFER_YT_IPV4.load(std::sync::atomic::Ordering::Relaxed);
    let (primary, secondary) = if prefer_v4 {
        (yt_ipv4_client(), client)
    } else {
        (client, yt_ipv4_client())
    };

    let primary_res = tokio::time::timeout(INNERTUBE_CONNECT_RACE_TIMEOUT, send_once(primary)).await;
    let res = match primary_res {
        Ok(Ok(ok)) => ok,
        primary_fail => {
            let primary_err = match primary_fail {
                Ok(Err(e)) => format_reqwest_err(&e),
                Err(_) => "operation timed out".to_string(),
                Ok(Ok(_)) => unreachable!(),
            };
            let is_connect_or_timeout = primary_err.to_ascii_lowercase().contains("connect")
                || primary_err.to_ascii_lowercase().contains("timed out")
                || primary_err.to_ascii_lowercase().contains("reset")
                || primary_err.to_ascii_lowercase().contains("handshake");
            if !is_connect_or_timeout {
                return Err(format!("network: {primary_err}"));
            }
            logger::log(
                "yt",
                format!(
                    "Primary YT transport failed ({primary_err}); retrying via {}",
                    if prefer_v4 { "default" } else { "IPv4 direct" }
                ),
            );
            match send_once(secondary).await {
                Ok(ok) => {
                    PREFER_YT_IPV4.store(!prefer_v4, std::sync::atomic::Ordering::Relaxed);
                    ok
                }
                Err(e) => return Err(format!("network: {}", format_reqwest_err(&e))),
            }
        }
    };
    let res = res.error_for_status().map_err(|e| format!("http: {e}"))?;

    let payload: Value = res.json().await.map_err(|e| format!("json: {e}"))?;

    let status = payload["playabilityStatus"]["status"].as_str().unwrap_or("");
    if status != "OK" {
        let reason = payload["playabilityStatus"]["reason"]
            .as_str()
            .unwrap_or(status);
        return Err(format!("playability={reason}"));
    }

    let audio_cfg = &payload["playerConfig"]["audioConfig"];
    let loudness_db = audio_cfg["loudnessDb"]
        .as_f64()
        .or_else(|| audio_cfg["perceptualLoudnessDb"].as_f64())
        .filter(|v| v.is_finite())
        .map(|v| v as f32);

    let formats = payload["streamingData"]["adaptiveFormats"]
        .as_array()
        .ok_or_else(|| "no adaptiveFormats".to_string())?;

    let response_id = payload["videoDetails"]["videoId"].as_str();
    if response_id.is_some_and(|id| id != video_id) {
        return Err("YouTube вернул запись с другим идентификатором".to_string());
    }
    let video_duration = read_u64(&payload["videoDetails"]["lengthSeconds"])
        .and_then(|seconds| seconds.checked_mul(1000))
        .unwrap_or(0);
    let mut mp4_candidates = Vec::new();
    for fmt in formats {
        let mime = fmt["mimeType"].as_str().unwrap_or("");
        if !mime.starts_with("audio/mp4") {
            continue;
        }
        let url = fmt["url"].as_str().unwrap_or("");
        if url.is_empty() {
            continue;
        }
        let itag = fmt["itag"].as_i64().unwrap_or(0);
        let bitrate = fmt["bitrate"]
            .as_u64()
            .or_else(|| fmt["averageBitrate"].as_u64())
            .unwrap_or(0);
        let content_length = fmt["contentLength"]
            .as_u64()
            .or_else(|| fmt["contentLength"].as_str().and_then(|s| s.parse::<u64>().ok()))
            .or_else(|| parse_clen_from_url(url));
        let duration_ms = read_u64(&fmt["approxDurationMs"])
            .filter(|&ms| ms > 0)
            .unwrap_or(video_duration);
        mp4_candidates.push((itag, bitrate, url, content_length, duration_ms));
    }

    if mp4_candidates.is_empty() {
        return Err("no direct audio/mp4 formats".to_string());
    }

    let preferred_itags = [141_i64, 140, 139];
    let (_, _, chosen_url, chosen_clen, duration_ms) = preferred_itags
        .iter()
        .find_map(|&wanted| {
            mp4_candidates
                .iter()
                .find(|(itag, ..)| *itag == wanted)
                .copied()
        })
        .or_else(|| {
            mp4_candidates
                .into_iter()
                .max_by_key(|(_, br, ..)| *br)
        })
        .ok_or_else(|| "empty candidate list".to_string())?;

    if verify_stream {
        assert_stream_reachable(client, chosen_url, chosen_clen, profile.user_agent).await?;
    }

    Ok(ResolvedRelayStream {
        url: chosen_url.to_string(),
        is_hls: false,
        source: "youtube".to_string(),
        recording_id: Some(video_id.to_string()),
        duration_ms,
        loudness_db,
        content_length: chosen_clen,
        user_agent: Some(profile.user_agent.to_string()),
    })
}

fn read_u64(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn ordered_profile_indices_puts_sticky_winner_first() {
        assert_eq!(ordered_profile_indices(0, 3), vec![0, 1, 2]);
        assert_eq!(ordered_profile_indices(1, 3), vec![1, 0, 2]);
        assert_eq!(ordered_profile_indices(2, 3), vec![2, 0, 1]);
        assert_eq!(ordered_profile_indices(99, 3), vec![0, 1, 2]);
    }

    #[tokio::test]
    #[ignore]
    async fn test_live_youtube_resolve() {
        let api = crate::api::LinerApi::new(None);

        for id in ["enIs5hIdA_A", "fPDo_OA5nJg", "WcqzljWYK4s"] {
            let t0 = Instant::now();
            let resolved = resolve_youtube_audio(api.http(), id)
                .await
                .unwrap_or_else(|e| panic!("resolve {id} failed: {e}"));
            eprintln!(
                "[test] {id} resolved in {}ms clen={:?} loudness={:?}",
                t0.elapsed().as_millis(),
                resolved.content_length,
                resolved.loudness_db
            );
            let t1 = Instant::now();
            let bytes = crate::audio::download_progressive_bytes(api.http(), &resolved)
                .await
                .unwrap_or_else(|e| panic!("download {id} failed: {e}"));
            eprintln!(
                "[test] {id} downloaded {} bytes in {}ms",
                bytes.len(),
                t1.elapsed().as_millis()
            );
            assert!(!bytes.is_empty(), "{id} downloaded empty bytes");
            if let Some(clen) = resolved.content_length {
                assert_eq!(bytes.len() as u64, clen, "{id} length mismatch");
            }
        }
    }
}
