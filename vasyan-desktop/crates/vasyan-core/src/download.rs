use crate::audio::measure_bytes_loudness_db;
use reqwest::{Client, Url};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

const CHUNK_SIZE: u64 = 512 * 1024;
const MAX_RETRIES: usize = 3;

#[derive(Debug, Clone)]
pub struct DownloadResult {
    pub bytes_written: u64,
    pub loudness_db: Option<f32>,
}

/// Parses an HLS media playlist and returns URLs in download order,
/// preserving `#EXT-X-MAP:URI="..."` init segments for fMP4 playback.
pub fn parse_hls_media_playlist(playlist_text: &str, base_url: &Url) -> Vec<String> {
    let mut urls = Vec::new();
    let mut last_map_url: Option<String> = None;

    for raw_line in playlist_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            if let Some(uri_start) = rest.find("URI=\"") {
                let after = &rest[uri_start + 5..];
                if let Some(uri_end) = after.find('"') {
                    let uri = &after[..uri_end];
                    if let Ok(resolved) = base_url.join(uri) {
                        let resolved_str = resolved.to_string();
                        if last_map_url.as_deref() != Some(resolved_str.as_str()) {
                            urls.push(resolved_str.clone());
                            last_map_url = Some(resolved_str);
                        }
                    }
                }
            }
        } else if !line.starts_with('#') {
            if let Ok(resolved) = base_url.join(line) {
                urls.push(resolved.to_string());
            }
        }
    }

    urls
}

async fn fetch_bytes_with_retry(client: &Client, url: &str) -> Result<Vec<u8>, String> {
    let mut last_err = String::new();
    for attempt in 0..MAX_RETRIES {
        match client.get(url).send().await {
            Ok(resp) => {
                if resp.status().is_success() {
                    match resp.bytes().await {
                        Ok(bytes) => return Ok(bytes.to_vec()),
                        Err(e) => last_err = format!("Read body failed: {}", e.without_url()),
                    }
                } else {
                    last_err = format!("HTTP {}", resp.status());
                }
            }
            Err(e) => last_err = format!("Request failed: {}", e.without_url()),
        }
        if attempt + 1 < MAX_RETRIES {
            tokio::time::sleep(std::time::Duration::from_millis(300 * (attempt as u64 + 1))).await;
        }
    }
    Err(last_err)
}

async fn download_hls_bytes(client: &Client, url: &str) -> Result<Vec<u8>, String> {
    let base_url = Url::parse(url).map_err(|e| format!("Invalid HLS URL: {e}"))?;
    let playlist_bytes = fetch_bytes_with_retry(client, url).await?;
    let playlist_text = String::from_utf8(playlist_bytes)
        .map_err(|e| format!("Invalid UTF-8 in HLS playlist: {e}"))?;

    let non_comment: Vec<&str> = playlist_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    if non_comment.is_empty() {
        return Err("Empty HLS playlist".to_string());
    }

    let segment_urls = if non_comment
        .iter()
        .any(|l| l.to_ascii_lowercase().contains(".m3u8"))
    {
        let sub_url = base_url
            .join(non_comment[0])
            .map_err(|e| format!("Invalid sub-playlist URL: {e}"))?;
        let sub_bytes = fetch_bytes_with_retry(client, sub_url.as_str()).await?;
        let sub_text = String::from_utf8(sub_bytes)
            .map_err(|e| format!("Invalid UTF-8 in HLS sub-playlist: {e}"))?;
        parse_hls_media_playlist(&sub_text, &sub_url)
    } else {
        parse_hls_media_playlist(&playlist_text, &base_url)
    };

    if segment_urls.is_empty() {
        return Err("No HLS segments found".to_string());
    }

    let mut combined = Vec::new();
    for seg_url in segment_urls {
        let seg = fetch_bytes_with_retry(client, &seg_url).await?;
        combined.extend_from_slice(&seg);
    }
    Ok(combined)
}

async fn download_progressive_bytes(client: &Client, url: &str) -> Result<Vec<u8>, String> {
    let parsed = Url::parse(url).map_err(|e| format!("Invalid URL: {e}"))?;
    let is_googlevideo = parsed
        .host_str()
        .map(|h| h.to_ascii_lowercase().ends_with(".googlevideo.com"))
        .unwrap_or(false);

    if !is_googlevideo {
        return fetch_bytes_with_retry(client, url).await;
    }

    let clen = parsed
        .query_pairs()
        .find(|(k, _)| k == "clen")
        .and_then(|(_, v)| v.parse::<u64>().ok())
        .filter(|&n| n > 0);

    let Some(total_len) = clen else {
        return fetch_bytes_with_retry(client, url).await;
    };

    let mut combined = Vec::with_capacity(total_len as usize);
    let mut start: u64 = 0;
    while start < total_len {
        let end = (start + CHUNK_SIZE - 1).min(total_len - 1);
        let mut ranged = parsed.clone();
        ranged
            .query_pairs_mut()
            .append_pair("range", &format!("{start}-{end}"));
        let chunk = fetch_bytes_with_retry(client, ranged.as_str()).await?;
        if chunk.is_empty() {
            break;
        }
        combined.extend_from_slice(&chunk);
        start = end + 1;
    }

    if combined.is_empty() {
        return fetch_bytes_with_retry(client, url).await;
    }
    Ok(combined)
}

/// Downloads a progressive or HLS audio stream to `dest` atomically, then measures
/// ITU-R BS.1770 loudness via Symphonia.
pub async fn download_url_to_file(
    client: &Client,
    url: &str,
    is_hls: bool,
    dest: &Path,
) -> Result<DownloadResult, String> {
    let bytes = if is_hls {
        download_hls_bytes(client, url).await?
    } else {
        download_progressive_bytes(client, url).await?
    };

    if bytes.is_empty() {
        return Err("Downloaded audio is empty".to_string());
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Create dir failed: {e}"))?;
    }

    let part_path = dest.with_extension("audio.part");
    {
        let mut file =
            fs::File::create(&part_path).map_err(|e| format!("Create part file failed: {e}"))?;
        file.write_all(&bytes)
            .map_err(|e| format!("Write part file failed: {e}"))?;
        file.flush()
            .map_err(|e| format!("Flush part file failed: {e}"))?;
    }

    let _ = fs::remove_file(dest);
    fs::rename(&part_path, dest).map_err(|e| format!("Finalize download failed: {e}"))?;

    let bytes_written = bytes.len() as u64;
    let loudness_db = tokio::task::spawn_blocking(move || {
        measure_bytes_loudness_db(Arc::new(bytes))
    })
    .await
    .ok()
    .flatten();

    Ok(DownloadResult {
        bytes_written,
        loudness_db,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hls_preserves_ext_x_map() {
        let base = Url::parse("https://vasyan-worker.vasyan.workers.dev/v1/stream/play.m3u8?videoId=sp:1").unwrap();
        let playlist = "\
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-MAP:URI=\"/v1/stream/seg?u=init\"
#EXTINF:9.984,
/v1/stream/seg?u=seg0
#EXTINF:9.984,
/v1/stream/seg?u=seg1
#EXT-X-ENDLIST
";
        let urls = parse_hls_media_playlist(playlist, &base);
        assert_eq!(
            urls,
            vec![
                "https://vasyan-worker.vasyan.workers.dev/v1/stream/seg?u=init",
                "https://vasyan-worker.vasyan.workers.dev/v1/stream/seg?u=seg0",
                "https://vasyan-worker.vasyan.workers.dev/v1/stream/seg?u=seg1",
            ]
        );
    }
}
