use crate::logger;
use crate::models::ResolvedRelayStream;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

struct InnertubeProfile {
    client_name: &'static str,
    client_version: &'static str,
    client_id_header: &'static str,
    user_agent: &'static str,
    os_name: &'static str,
    os_version: &'static str,
    device_make: &'static str,
    device_model: &'static str,
    android_sdk_version: Option<u32>,
}

const PROFILES: &[InnertubeProfile] = &[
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
];

fn normalize_video_id(raw: &str) -> Result<&str, String> {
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
    let video_id = normalize_video_id(track_id)?;
    let mut failures = Vec::new();

    for profile in PROFILES {
        match try_profile(client, video_id, profile).await {
            Ok(stream) => {
                logger::log(
                    "yt",
                    format!(
                        "Resolved {video_id} via {} (loudness={:?})",
                        profile.client_name, stream.loudness_db
                    ),
                );
                return Ok(stream);
            }
            Err(err) => {
                logger::log(
                    "yt",
                    format!("{} failed for {video_id}: {err}", profile.client_name),
                );
                let is_network = err.starts_with("network:");
                failures.push(format!("{}: {err}", profile.client_name));
                if is_network {
                    break;
                }
            }
        }
    }

    Err(format!("YouTube Innertube failed ({})", failures.join("; ")))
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

async fn try_profile(
    client: &Client,
    video_id: &str,
    profile: &InnertubeProfile,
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

    let res = client
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .timeout(Duration::from_secs(5))
        .header("Origin", "https://www.youtube.com")
        .header("X-YouTube-Client-Name", profile.client_id_header)
        .header("X-YouTube-Client-Version", profile.client_version)
        .header("User-Agent", profile.user_agent)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("network: {}", format_reqwest_err(&e)))?
        .error_for_status()
        .map_err(|e| format!("http: {e}"))?;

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

    let mut mp4_candidates: Vec<(i64, u64, String)> = Vec::new();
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
        mp4_candidates.push((itag, bitrate, url.to_string()));
    }

    if mp4_candidates.is_empty() {
        return Err("no direct audio/mp4 formats".to_string());
    }

    let preferred_itags = [141_i64, 140, 139];
    let chosen_url = preferred_itags
        .iter()
        .find_map(|&wanted| {
            mp4_candidates
                .iter()
                .find(|(itag, _, _)| *itag == wanted)
                .map(|(_, _, u)| u.clone())
        })
        .or_else(|| {
            mp4_candidates
                .into_iter()
                .max_by_key(|(_, br, _)| *br)
                .map(|(_, _, u)| u)
        })
        .ok_or_else(|| "empty candidate list".to_string())?;

    Ok(ResolvedRelayStream {
        url: chosen_url,
        is_hls: false,
        source: "youtube".to_string(),
        loudness_db,
    })
}
