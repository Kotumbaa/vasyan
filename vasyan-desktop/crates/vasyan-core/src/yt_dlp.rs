use crate::models::{ResolvedRelayStream, Track};
use serde_json::Value;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop {
    use super::*;
    use crate::logger;
    use std::path::PathBuf;
    use std::process::Stdio;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    const MISSING_CACHE_TTL: Duration = Duration::from_secs(60);
    const RESOLVE_TIMEOUT: Duration = Duration::from_secs(12);
    const FORMAT_SELECTOR: &str =
        "141/140/139/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/bestaudio[ext=mp3]";

    struct LookupCache {
        path: Option<PathBuf>,
        checked_at: Instant,
    }

    static BIN_CACHE: OnceLock<Mutex<Option<LookupCache>>> = OnceLock::new();

    #[cfg(windows)]
    const EXE_NAME: &str = "yt-dlp.exe";
    #[cfg(not(windows))]
    const EXE_NAME: &str = "yt-dlp";

    pub fn find_yt_dlp_binary() -> Option<PathBuf> {
        let cache = BIN_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock() {
            if let Some(entry) = guard.as_ref() {
                match &entry.path {
                    Some(p) if p.is_file() => return Some(p.clone()),
                    None if entry.checked_at.elapsed() < MISSING_CACHE_TTL => return None,
                    _ => {}
                }
            }
        }

        let found = locate_yt_dlp_uncached();
        match &found {
            Some(p) => logger::log("yt-dlp", format!("Using binary: {}", p.display())),
            None => logger::log("yt-dlp", "Binary not found in env, app dir, or PATH"),
        }
        if let Ok(mut guard) = cache.lock() {
            *guard = Some(LookupCache {
                path: found.clone(),
                checked_at: Instant::now(),
            });
        }
        found
    }

    pub(crate) fn parse_path_entries(raw: &std::ffi::OsStr) -> Vec<PathBuf> {
        #[cfg(windows)]
        {
            raw.to_string_lossy()
                .split(';')
                .map(|entry| entry.trim().trim_matches('"').trim())
                .filter(|entry| !entry.is_empty())
                .map(PathBuf::from)
                .collect()
        }
        #[cfg(not(windows))]
        {
            std::env::split_paths(raw).collect()
        }
    }

    fn locate_yt_dlp_uncached() -> Option<PathBuf> {
        if let Ok(raw) = std::env::var("VASYAN_YT_DLP_PATH") {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                let p = PathBuf::from(trimmed);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let candidate = dir.join(EXE_NAME);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        let app_bin = crate::storage::app_data_dir().join("bin").join(EXE_NAME);
        if app_bin.is_file() {
            return Some(app_bin);
        }
        if let Some(paths) = std::env::var_os("PATH") {
            for dir in parse_path_entries(&paths) {
                let candidate = dir.join(EXE_NAME);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    pub fn is_available() -> bool {
        find_yt_dlp_binary().is_some()
    }

    pub async fn resolve_youtube_track(track: &Track) -> Result<ResolvedRelayStream, String> {
        let video_id = crate::innertube::normalize_video_id(&track.id)?;
        let stream = resolve_youtube_audio(video_id).await?;
        crate::recording::check_duration(track.duration_ms, stream.duration_ms)?;
        Ok(stream)
    }

    pub async fn resolve_youtube_audio(video_id: &str) -> Result<ResolvedRelayStream, String> {
        let video_id = crate::innertube::normalize_video_id(video_id)?;
        let bin = find_yt_dlp_binary().ok_or_else(|| "yt-dlp не найден".to_string())?;
        let url = format!("https://www.youtube.com/watch?v={video_id}");

        let mut cmd = tokio::process::Command::new(&bin);
        cmd.args([
            "--no-warnings",
            "--no-playlist",
            "--dump-single-json",
            "-f",
            FORMAT_SELECTOR,
            &url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let output = tokio::time::timeout(RESOLVE_TIMEOUT, cmd.output())
            .await
            .map_err(|_| "yt-dlp: превышено время ожидания".to_string())?
            .map_err(|e| format!("yt-dlp: не удалось запустить процесс: {e}"))?;

        if !output.status.success() {
            let reason = extract_stderr_error(&output.stderr);
            logger::log("yt-dlp", format!("Failed for {video_id}: {reason}"));
            return Err(format!("yt-dlp: {reason}"));
        }

        let (stream, ext) = parse_yt_dlp_json_with_ext(video_id, &output.stdout)?;
        logger::log(
            "yt-dlp",
            format!(
                "Resolved {video_id} (ext={ext}, is_hls={}, dur={}ms)",
                stream.is_hls, stream.duration_ms
            ),
        );
        Ok(stream)
    }

    fn extract_stderr_error(stderr: &[u8]) -> String {
        let text = String::from_utf8_lossy(stderr);
        let picked = text
            .lines()
            .find(|line| line.trim_start().starts_with("ERROR:"))
            .or_else(|| text.lines().find(|line| !line.trim().is_empty()))
            .unwrap_or("ошибка выполнения");
        let sanitized = picked
            .split_whitespace()
            .filter(|tok| !tok.starts_with("http://") && !tok.starts_with("https://"))
            .collect::<Vec<_>>()
            .join(" ");
        let max_len = 200;
        if sanitized.chars().count() > max_len {
            sanitized.chars().take(max_len).collect()
        } else if sanitized.is_empty() {
            "ошибка выполнения".to_string()
        } else {
            sanitized
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use desktop::{find_yt_dlp_binary, is_available, resolve_youtube_audio, resolve_youtube_track};

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn is_available() -> bool {
    false
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn resolve_youtube_track(_track: &Track) -> Result<ResolvedRelayStream, String> {
    Err("yt-dlp недоступен на мобильных платформах".to_string())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn resolve_youtube_audio(_video_id: &str) -> Result<ResolvedRelayStream, String> {
    Err("yt-dlp недоступен на мобильных платформах".to_string())
}

#[allow(dead_code)]
fn parse_yt_dlp_json(video_id: &str, stdout: &[u8]) -> Result<ResolvedRelayStream, String> {
    parse_yt_dlp_json_with_ext(video_id, stdout).map(|(stream, _)| stream)
}

fn parse_yt_dlp_json_with_ext(
    video_id: &str,
    stdout: &[u8],
) -> Result<(ResolvedRelayStream, String), String> {
    let payload: Value =
        serde_json::from_slice(stdout).map_err(|e| format!("yt-dlp: ошибка JSON: {e}"))?;

    if let Some(id) = payload["id"].as_str() {
        if id != video_id {
            return Err("yt-dlp вернул запись с другим идентификатором".to_string());
        }
    }

    let url = payload["url"]
        .as_str()
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .ok_or_else(|| "yt-dlp не вернул прямую ссылку на аудио".to_string())?;

    let ext = payload["ext"]
        .as_str()
        .unwrap_or("")
        .to_ascii_lowercase();
    let acodec = payload["acodec"]
        .as_str()
        .unwrap_or("")
        .to_ascii_lowercase();

    let supported_ext = matches!(ext.as_str(), "m4a" | "mp4" | "mp3" | "ogg" | "flac" | "wav");
    let supported_codec = ["mp4a", "mp3", "aac", "vorbis", "flac"]
        .iter()
        .any(|prefix| acodec.starts_with(prefix));

    if (ext == "webm" || acodec.starts_with("opus")) && !(supported_ext || supported_codec) {
        return Err(format!(
            "yt-dlp: неподдерживаемый формат ({ext}/{acodec})"
        ));
    }
    if !ext.is_empty() && !supported_ext && !supported_codec {
        return Err(format!(
            "yt-dlp: неподдерживаемый формат ({ext}/{acodec})"
        ));
    }

    let protocol = payload["protocol"].as_str().unwrap_or("");
    let is_hls = protocol.contains("m3u8") || url.contains(".m3u8");

    let duration_ms = payload["duration"]
        .as_f64()
        .filter(|d| d.is_finite() && *d > 0.0)
        .map(|d| (d * 1000.0).round() as u64)
        .unwrap_or(0);

    let content_length = payload["filesize"]
        .as_u64()
        .or_else(|| payload["filesize_approx"].as_u64())
        .or_else(|| crate::innertube::parse_clen_from_url(url));

    let user_agent = payload["http_headers"]["User-Agent"]
        .as_str()
        .map(str::to_string);

    let stream = ResolvedRelayStream {
        url: url.to_string(),
        is_hls,
        source: "yt-dlp".to_string(),
        recording_id: Some(video_id.to_string()),
        duration_ms,
        loudness_db: None,
        content_length,
        user_agent,
    };
    Ok((stream, ext))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_m4a_output() {
        let json = br#"{
            "id": "54TahBv6q2U",
            "url": "https://rr1.googlevideo.com/videoplayback?clen=1666892&itag=140",
            "ext": "m4a",
            "acodec": "mp4a.40.2",
            "protocol": "https",
            "duration": 103.4,
            "filesize": 1666892,
            "http_headers": { "User-Agent": "Mozilla/5.0 Test" }
        }"#;
        let stream = parse_yt_dlp_json("54TahBv6q2U", json).unwrap();
        assert_eq!(stream.source, "yt-dlp");
        assert_eq!(stream.recording_id.as_deref(), Some("54TahBv6q2U"));
        assert!(!stream.is_hls);
        assert_eq!(stream.duration_ms, 103_400);
        assert_eq!(stream.content_length, Some(1_666_892));
        assert_eq!(stream.user_agent.as_deref(), Some("Mozilla/5.0 Test"));
    }

    #[test]
    fn parses_hls_m3u8_output() {
        let json = br#"{
            "id": "54TahBv6q2U",
            "url": "https://manifest.googlevideo.com/api/manifest/hls_playlist/index.m3u8",
            "ext": "mp4",
            "acodec": "mp4a.40.2",
            "protocol": "m3u8_native",
            "duration": 120
        }"#;
        let stream = parse_yt_dlp_json("54TahBv6q2U", json).unwrap();
        assert!(stream.is_hls);
        assert_eq!(stream.duration_ms, 120_000);
    }

    #[test]
    fn rejects_mismatched_video_id() {
        let json = br#"{
            "id": "OTHERID1234",
            "url": "https://rr1.googlevideo.com/videoplayback?itag=140",
            "ext": "m4a",
            "acodec": "mp4a.40.2"
        }"#;
        assert!(parse_yt_dlp_json("54TahBv6q2U", json).is_err());
    }

    #[test]
    fn rejects_webm_opus_output() {
        let json = br#"{
            "id": "54TahBv6q2U",
            "url": "https://rr1.googlevideo.com/videoplayback?itag=251",
            "ext": "webm",
            "acodec": "opus"
        }"#;
        assert!(parse_yt_dlp_json("54TahBv6q2U", json).is_err());
    }

    #[test]
    fn rejects_missing_url() {
        let json = br#"{
            "id": "54TahBv6q2U",
            "ext": "m4a",
            "acodec": "mp4a.40.2"
        }"#;
        assert!(parse_yt_dlp_json("54TahBv6q2U", json).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn parses_windows_path_with_unclosed_quote() {
        let raw = std::ffi::OsStr::new(
            r#"C:\Program Files\NVIDIA Corporation\Nsight Compute 2026.4.0";C:\Users\svyat\AppData\Local\Programs\Python\Python313\Scripts"#,
        );
        let entries = desktop::parse_path_entries(raw);
        assert!(entries.contains(&std::path::PathBuf::from(
            r#"C:\Users\svyat\AppData\Local\Programs\Python\Python313\Scripts"#,
        )));
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    #[ignore = "requires yt-dlp installed locally"]
    fn finds_local_yt_dlp_binary() {
        let bin = find_yt_dlp_binary().expect("yt-dlp should be found");
        assert!(bin.is_file(), "{}", bin.display());
    }
}
