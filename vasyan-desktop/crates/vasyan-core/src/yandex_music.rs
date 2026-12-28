use crate::logger;
use crate::models::{ResolvedRelayStream, Track};
use crate::recording::{check_duration, durations_match, normalize_name};
use crate::storage::{self, YandexOAuthSession};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use reqwest::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const OAUTH_URL: &str =
    "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d";

const API_BASE: &str = "https://api.music.yandex.net";
const GET_FILE_INFO_SECRET: &str = "kzqU4XhfCaY6B6JTHODeq5";
const CLIENT_HEADER: &str = "YandexMusicDesktopAppWindows/5.25.0";
const USER_AGENT: &str = "Yandex-Music-API";
const LOSSLESS_CODECS: &str = "flac,flac-mp4,aac-mp4,aac,mp3";
const FALLBACK_CODECS: &str = "aac-mp4,aac,mp3";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

const UNWANTED_TAGS: &[&str] = &[
    "remix",
    "cover",
    "slowed",
    "reverb",
    "sped up",
    "nightcore",
    "8d",
    "live",
    "acoustic",
    "instrumental",
    "karaoke",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YandexAccountStatus {
    pub login: String,
    pub has_plus: bool,
}

pub fn is_connected() -> bool {
    storage::load_yandex_oauth().is_some()
}

pub fn saved_account_status() -> Option<YandexAccountStatus> {
    let session = storage::load_yandex_oauth()?;
    Some(YandexAccountStatus {
        login: session.login.unwrap_or_else(|| "Yandex".to_string()),
        has_plus: session.has_plus,
    })
}

pub fn disconnect() {
    storage::clear_yandex_oauth();
}

/// Extracts an OAuth token from either a raw token string or a full `music.yandex.ru/#access_token=...` URL.
pub fn extract_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let candidate = if let Some(idx) = trimmed.find("access_token=") {
        let after = &trimmed[idx + "access_token=".len()..];
        let end = after
            .find(|c: char| c == '&' || c == '#' || c.is_whitespace())
            .unwrap_or(after.len());
        &after[..end]
    } else if let Some(rest) = trimmed
        .strip_prefix("OAuth ")
        .or_else(|| trimmed.strip_prefix("oauth "))
        .or_else(|| trimmed.strip_prefix("Bearer "))
        .or_else(|| trimmed.strip_prefix("bearer "))
    {
        rest.trim()
    } else {
        trimmed
    };

    if candidate.len() >= 16
        && candidate.is_ascii()
        && !candidate.chars().any(char::is_whitespace)
    {
        Some(candidate.to_string())
    } else {
        None
    }
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;
    let mut padded_key = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = Sha256::digest(key);
        padded_key[..32].copy_from_slice(&hashed);
    } else {
        padded_key[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= padded_key[i];
        opad[i] ^= padded_key[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

fn sign_get_file_info(
    ts: u64,
    track_id: &str,
    quality: &str,
    codecs: &str,
    transport: &str,
) -> String {
    let codecs_joined = codecs.replace(',', "");
    let msg = format!("{ts}{track_id}{quality}{codecs_joined}{transport}");
    let digest = hmac_sha256(GET_FILE_INFO_SECRET.as_bytes(), msg.as_bytes());
    STANDARD.encode(digest).trim_end_matches('=').to_string()
}

fn apply_headers(req: reqwest::RequestBuilder, token: &str) -> reqwest::RequestBuilder {
    req.header("Authorization", format!("OAuth {token}"))
        .header("X-Yandex-Music-Client", CLIENT_HEADER)
        .header("User-Agent", USER_AGENT)
        .timeout(REQUEST_TIMEOUT)
}

pub async fn verify_and_save_token(
    client: &Client,
    raw_input: &str,
) -> Result<YandexAccountStatus, String> {
    let token = extract_token(raw_input)
        .ok_or_else(|| "Не удалось распознать OAuth-токен Яндекс Музыки".to_string())?;

    let resp = apply_headers(client.get(format!("{API_BASE}/account/status")), &token)
        .send()
        .await
        .map_err(|e| format!("Ошибка сети при проверке токена: {}", e.without_url()))?;

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err("Токен Яндекс Музыки отклонён или истёк".to_string());
    }
    if !status.is_success() {
        return Err(format!("Яндекс Музыка вернула HTTP {status}"));
    }

    let payload: Value = resp
        .json()
        .await
        .map_err(|e| format!("Ошибка ответа Яндекс Музыки: {}", e.without_url()))?;

    let account = &payload["result"]["account"];
    let uid = account["uid"]
        .as_i64()
        .map(|v| v.to_string())
        .or_else(|| account["uid"].as_str().map(str::to_string));
    let login = account["login"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if uid.is_none() && login.is_none() {
        return Err("Не удалось получить данные аккаунта Яндекс Музыки".to_string());
    }

    let display_login = login.unwrap_or_else(|| "Yandex".to_string());
    let has_plus = payload["result"]["plus"]["hasPlus"]
        .as_bool()
        .unwrap_or(false);

    storage::save_yandex_oauth(&YandexOAuthSession {
        token,
        login: Some(display_login.clone()),
        has_plus,
    })?;

    logger::log("yandex", format!("Connected account (has_plus={has_plus})"));
    Ok(YandexAccountStatus {
        login: display_login,
        has_plus,
    })
}

fn contains_tag(haystack: &str, tag: &str) -> bool {
    let mut padded_hay = String::with_capacity(haystack.len() + 2);
    padded_hay.push(' ');
    padded_hay.push_str(haystack);
    padded_hay.push(' ');
    let needle = format!(" {tag} ");
    padded_hay.contains(&needle)
}

fn strip_benign_suffixes(title: &str) -> String {
    let mut out = title.to_string();
    for marker in ["(feat", "[feat", "(ft.", "[ft.", "(explicit", "[explicit"] {
        if let Some(idx) = out.to_lowercase().find(marker) {
            out.truncate(idx);
        }
    }
    normalize_name(&out)
}

fn pick_matching_tracks(reference: &Track, candidates: &[Value]) -> Vec<(String, u64)> {
    let ref_title = normalize_name(&reference.title);
    let ref_title_clean = strip_benign_suffixes(&reference.title);
    let ref_artist = reference
        .artists
        .first()
        .map(|a| normalize_name(&a.name))
        .unwrap_or_default();
    if ref_title.is_empty() || ref_artist.is_empty() {
        return Vec::new();
    }

    let mut ranked: Vec<(u8, u64, String, u64)> = Vec::new();
    for cand in candidates {
        if cand["available"].as_bool() == Some(false) {
            continue;
        }
        let Some(ym_id) = cand["id"]
            .as_i64()
            .map(|n| n.to_string())
            .or_else(|| cand["id"].as_u64().map(|n| n.to_string()))
            .or_else(|| cand["id"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string))
        else {
            continue;
        };

        let raw_title = cand["title"].as_str().unwrap_or("");
        let version = cand["version"].as_str().unwrap_or("");
        let full_raw = if version.trim().is_empty() {
            raw_title.to_string()
        } else {
            format!("{raw_title} {version}")
        };

        let cand_title_norm = normalize_name(raw_title);
        let cand_full_norm = normalize_name(&full_raw);
        let cand_clean_norm = strip_benign_suffixes(raw_title);

        if UNWANTED_TAGS
            .iter()
            .any(|tag| contains_tag(&cand_full_norm, tag) && !contains_tag(&ref_title, tag))
        {
            continue;
        }

        let title_rank = if cand_full_norm == ref_title || cand_title_norm == ref_title {
            0u8
        } else if !ref_title_clean.is_empty() && cand_clean_norm == ref_title_clean {
            1u8
        } else {
            continue;
        };

        let artists_ok = cand["artists"]
            .as_array()
            .map(|arr| {
                arr.iter().any(|a| {
                    let cand_artist = normalize_name(a["name"].as_str().unwrap_or(""));
                    !cand_artist.is_empty()
                        && (cand_artist == ref_artist
                            || reference
                                .artists
                                .iter()
                                .any(|ra| normalize_name(&ra.name) == cand_artist))
                })
            })
            .unwrap_or(false);
        if !artists_ok {
            continue;
        }

        let cand_dur_ms = cand["durationMs"]
            .as_u64()
            .or_else(|| cand["durationMs"].as_f64().map(|v| v.round() as u64))
            .unwrap_or(0);
        if reference.duration_ms > 0
            && cand_dur_ms > 0
            && !durations_match(reference.duration_ms, cand_dur_ms)
        {
            continue;
        }

        let dur_diff = if reference.duration_ms > 0 && cand_dur_ms > 0 {
            reference.duration_ms.abs_diff(cand_dur_ms)
        } else {
            u64::MAX / 2
        };
        ranked.push((title_rank, dur_diff, ym_id, cand_dur_ms));
    }

    ranked.sort_by_key(|(title_rank, dur_diff, _, _)| (*title_rank, *dur_diff));
    ranked
        .into_iter()
        .map(|(_, _, id, dur)| (id, dur))
        .collect()
}

fn parse_file_info_response(
    track_id: &str,
    duration_ms: u64,
    payload: &Value,
) -> Result<(ResolvedRelayStream, String, String), String> {
    let info = &payload["result"]["downloadInfo"];
    let url = info["url"]
        .as_str()
        .or_else(|| info["urls"].as_array().and_then(|arr| arr.first()?.as_str()))
        .map(str::trim)
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .ok_or_else(|| "Яндекс Музыка не вернула ссылку на поток".to_string())?;

    let codec = info["codec"].as_str().unwrap_or("unknown").to_string();
    let quality = info["quality"].as_str().unwrap_or("unknown").to_string();
    let content_length = info["size"]
        .as_u64()
        .or_else(|| info["size"].as_str().and_then(|s| s.parse::<u64>().ok()))
        .filter(|&n| n > 0);

    let stream = ResolvedRelayStream {
        url: url.to_string(),
        is_hls: false,
        source: "yandex".to_string(),
        recording_id: Some(format!("ym:{track_id}")),
        duration_ms,
        loudness_db: None,
        content_length,
        user_agent: Some(USER_AGENT.to_string()),
    };
    Ok((stream, codec, quality))
}

async fn fetch_file_info(
    client: &Client,
    token: &str,
    ym_id: &str,
    duration_ms: u64,
    quality: &str,
    codecs: &str,
) -> Result<(ResolvedRelayStream, String, String), (Option<reqwest::StatusCode>, String)> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let transport = "raw";
    let sign = sign_get_file_info(ts, ym_id, quality, codecs, transport);
    let ts_str = ts.to_string();

    let resp = apply_headers(
        client.get(format!("{API_BASE}/get-file-info")).query(&[
            ("ts", ts_str.as_str()),
            ("trackId", ym_id),
            ("quality", quality),
            ("codecs", codecs),
            ("transports", transport),
            ("sign", sign.as_str()),
        ]),
        token,
    )
    .send()
    .await
    .map_err(|e| (None, format!("Ошибка сети Яндекс Музыки: {}", e.without_url())))?;

    let status = resp.status();
    if !status.is_success() {
        return Err((Some(status), format!("Яндекс Музыка вернула HTTP {status}")));
    }

    let payload: Value = resp
        .json()
        .await
        .map_err(|e| (None, format!("Ошибка JSON Яндекс Музыки: {}", e.without_url())))?;

    parse_file_info_response(ym_id, duration_ms, &payload).map_err(|e| (None, e))
}

pub async fn resolve_track(client: &Client, track: &Track) -> Result<ResolvedRelayStream, String> {
    let session = storage::load_yandex_oauth()
        .ok_or_else(|| "Токен Яндекс Музыки не настроен".to_string())?;
    let primary_artist = track
        .artists
        .first()
        .map(|a| a.name.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Не хватает метаданных для поиска в Яндекс Музыке".to_string())?;
    let title = track.title.trim();
    if title.is_empty() {
        return Err("Не хватает названия трека для поиска в Яндекс Музыке".to_string());
    }

    let query = format!("{primary_artist} {title}");
    let search_resp = apply_headers(
        client.get(format!("{API_BASE}/search")).query(&[
            ("text", query.as_str()),
            ("type", "track"),
            ("page", "0"),
        ]),
        &session.token,
    )
    .send()
    .await
    .map_err(|e| format!("Ошибка поиска в Яндекс Музыке: {}", e.without_url()))?;

    let status = search_resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err("Токен Яндекс Музыки отклонён или истёк".to_string());
    }
    if !status.is_success() {
        return Err(format!("Поиск Яндекс Музыки вернул HTTP {status}"));
    }

    let payload: Value = search_resp
        .json()
        .await
        .map_err(|e| format!("Ошибка ответа поиска Яндекс Музыки: {}", e.without_url()))?;

    let results = payload["result"]["tracks"]["results"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let matches = pick_matching_tracks(track, results);
    if matches.is_empty() {
        return Err("Подходящий трек в Яндекс Музыке не найден".to_string());
    }

    let mut last_err = "Поток Яндекс Музыки недоступен".to_string();
    for (ym_id, cand_dur_ms) in matches.into_iter().take(2) {
        let fetched = match fetch_file_info(
            client,
            &session.token,
            &ym_id,
            cand_dur_ms,
            "lossless",
            LOSSLESS_CODECS,
        )
        .await
        {
            Ok(ok) => Ok(ok),
            Err((Some(st), err))
                if matches!(
                    st,
                    reqwest::StatusCode::BAD_REQUEST
                        | reqwest::StatusCode::FORBIDDEN
                        | reqwest::StatusCode::NOT_FOUND
                ) =>
            {
                logger::log(
                    "yandex",
                    format!("Lossless unavailable for ym:{ym_id} ({err}), trying fallback codecs"),
                );
                fetch_file_info(
                    client,
                    &session.token,
                    &ym_id,
                    cand_dur_ms,
                    "nq",
                    FALLBACK_CODECS,
                )
                .await
                .map_err(|(_, e)| e)
            }
            Err((None, err)) => fetch_file_info(
                client,
                &session.token,
                &ym_id,
                cand_dur_ms,
                "nq",
                FALLBACK_CODECS,
            )
            .await
            .map_err(|(_, _)| err),
            Err((Some(_), err)) => Err(err),
        };

        match fetched {
            Ok((stream, codec, quality)) => {
                if let Err(dur_err) = check_duration(track.duration_ms, stream.duration_ms) {
                    last_err = dur_err;
                    continue;
                }
                logger::log(
                    "yandex",
                    format!("Resolved {} -> ym:{ym_id} (codec={codec}, quality={quality})", track.id),
                );
                return Ok(stream);
            }
            Err(err) => last_err = err,
        }
    }

    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TrackArtist;
    use serde_json::json;

    fn mk_track(title: &str, artist: &str, duration_ms: u64) -> Track {
        Track {
            id: "test_track".to_string(),
            title: title.to_string(),
            artists: vec![TrackArtist {
                id: None,
                name: artist.to_string(),
            }],
            album: None,
            duration_ms,
            cover: None,
        }
    }

    #[test]
    fn extracts_token_from_raw_and_redirect_url() {
        let fake = "fake_token_0123456789abcdef";
        assert_eq!(extract_token(fake).as_deref(), Some(fake));
        assert_eq!(
            extract_token(&format!("OAuth {fake}")).as_deref(),
            Some(fake)
        );
        assert_eq!(
            extract_token(&format!(
                "https://music.yandex.ru/#access_token={fake}&token_type=bearer&expires_in=31536000"
            ))
            .as_deref(),
            Some(fake)
        );
        assert!(extract_token("short").is_none());
        assert!(extract_token("   ").is_none());
    }

    #[test]
    fn hmac_sha256_matches_rfc_vector_and_sign_format() {
        let digest = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        let sig = sign_get_file_info(1700000000, "13371973", "lossless", LOSSLESS_CODECS, "raw");
        assert!(!sig.is_empty());
        assert!(!sig.ends_with('='));
    }

    #[test]
    fn pick_matching_tracks_prefers_exact_original_and_rejects_remix_and_wrong_duration() {
        let reference = mk_track("Heaven", "Depeche Mode", 248_000);
        let candidates = vec![
            json!({
                "id": 1,
                "title": "Heaven",
                "version": "Remix",
                "artists": [{ "name": "Depeche Mode" }],
                "durationMs": 248_000,
                "available": true
            }),
            json!({
                "id": 2,
                "title": "Heaven",
                "artists": [{ "name": "Depeche Mode" }],
                "durationMs": 290_000,
                "available": true
            }),
            json!({
                "id": 3,
                "title": "Heaven",
                "artists": [{ "name": "Depeche Mode" }],
                "durationMs": 247_500,
                "available": false
            }),
            json!({
                "id": 4,
                "title": "Heaven",
                "artists": [{ "name": "Other Artist" }],
                "durationMs": 248_000,
                "available": true
            }),
            json!({
                "id": 13371973,
                "title": "Heaven",
                "artists": [{ "name": "Depeche Mode" }],
                "durationMs": 248_080,
                "available": true
            }),
            json!({
                "id": 5,
                "title": "Heaven (feat. Someone)",
                "artists": [{ "name": "Depeche Mode" }],
                "durationMs": 248_010,
                "available": true
            }),
        ];
        let matches = pick_matching_tracks(&reference, &candidates);
        assert_eq!(matches.first().map(|(id, _)| id.as_str()), Some("13371973"));
        assert!(!matches.iter().any(|(id, _)| matches!(id.as_str(), "1" | "2" | "3" | "4")));
    }

    #[test]
    fn parses_get_file_info_flac_mp4_response() {
        let payload = json!({
            "result": {
                "downloadInfo": {
                    "trackId": "13371973",
                    "quality": "lossless",
                    "codec": "flac-mp4",
                    "transport": "raw",
                    "size": 25339806,
                    "urls": ["https://cdn.example.invalid/music/flac-mp4"]
                }
            }
        });
        let (stream, codec, quality) = parse_file_info_response("13371973", 248_080, &payload).unwrap();
        assert_eq!(stream.source, "yandex");
        assert_eq!(stream.recording_id.as_deref(), Some("ym:13371973"));
        assert!(!stream.is_hls);
        assert_eq!(stream.duration_ms, 248_080);
        assert_eq!(stream.content_length, Some(25_339_806));
        assert_eq!(codec, "flac-mp4");
        assert_eq!(quality, "lossless");
    }
}
