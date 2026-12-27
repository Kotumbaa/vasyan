//! Desktop updates from the official repository.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
}

use futures_lite::io::AsyncReadExt;
use reqwest::{Client, Response};
use semver::Version;
use sha2::{Digest, Sha256};
use std::time::Duration;

#[cfg(windows)]
mod install;
#[cfg(target_os = "macos")]
#[path = "updater/mac.rs"]
mod install;
#[cfg(all(test, windows))]
mod tests;
pub use install::prepare_restart;

const API: &str = "https://api.github.com/repos/Kotumbaa/vasyan/releases";
const PACKAGES: &str = "https://github.com/Kotumbaa/vasyan/releases/download";
const MAX_PACKAGE: u64 = 128 * 1024 * 1024;
const MAX_MANIFEST: u64 = 64 * 1024;
const BAD_HASH: &str = "Не совпала контрольная сумма SHA-256. Обновление отменено.";
const NO_HASH: &str = "У пакета нет проверяемой суммы SHA-256.";
#[cfg(target_os = "macos")]
const PREFIX: &str = "macos-v";
#[cfg(windows)]
const PREFIX: &str = "win-v";
#[cfg(target_os = "macos")]
const BAD_PACKAGE: &str = "Пакет повреждён или не подходит для этого Mac.";
#[cfg(windows)]
const BAD_PACKAGE: &str = "Пакет повреждён или не подходит для этой версии Windows.";
const NETWORK: &str = "Не удалось связаться с GitHub. Проверьте подключение и повторите попытку.";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Clone, Debug, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Update {
    pub version: String,
    pub notes: String,
    package: Asset,
    checksum: Option<Asset>,
}

impl Update {
    pub fn size_mb(&self) -> f64 {
        self.package.size as f64 / 1_048_576.0
    }
}

fn arch_name(arch: &str) -> Result<&'static str, String> {
    match arch {
        "x86_64" => Ok("x64"),
        "aarch64" => Ok("arm64"),
        _ => Err("Для этой архитектуры обновления пока недоступны.".into()),
    }
}

fn select(
    releases: Vec<Release>,
    current: &str,
    channel: UpdateChannel,
    arch: &str,
) -> Result<Option<Update>, String> {
    let current = Version::parse(current).map_err(|_| "Неизвестная версия приложения.")?;
    let arch = arch_name(arch)?;
    let mut candidates: Vec<_> = releases
        .into_iter()
        .filter_map(|release| {
            let version = Version::parse(release.tag_name.strip_prefix(PREFIX)?).ok()?;
            if release.draft
                || (channel == UpdateChannel::Stable
                    && (release.prerelease || !version.pre.is_empty()))
                || !version.cmp_precedence(&current).is_gt()
            {
                return None;
            }
            #[cfg(target_os = "macos")]
            let package = {
                let name = format!("Vasyan-{version}-macos-{arch}.zip");
                let mut matches = release.assets.iter().filter(|a| a.name == name);
                let package = matches.next()?.clone();
                if matches.next().is_some() { return None; }
                package
            };
            #[cfg(windows)]
            let base = format!("vasyan-{version}-win-{arch}");
            #[cfg(windows)]
            let short = format!("vasyan-win-{arch}");
            #[cfg(windows)]
            let package = ["zip", "exe"]
                .into_iter()
                .find_map(|ext| {
                    release.assets.iter().find(|a| {
                        a.name.eq_ignore_ascii_case(&format!("{base}.{ext}"))
                            || a.name.eq_ignore_ascii_case(&format!("{short}.{ext}"))
                    })
                })?
                .clone();
            Some((version, release, package))
        })
        .collect();
    candidates.sort_by(|a, b| a.0.cmp_precedence(&b.0));
    let Some((version, release, package)) = candidates.pop() else {
        return Ok(None);
    };
    if package.size == 0 || package.size > MAX_PACKAGE {
        return Err(BAD_PACKAGE.into());
    }
    let checksum = if let Some(digest) = &package.digest {
        parse_digest(digest)?;
        None
    } else {
        let sidecar = format!("{}.sha256", package.name);
        let asset = release
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(&sidecar))
            .or_else(|| {
                release.assets.iter().find(|a| {
                    a.name.eq_ignore_ascii_case("SHA256SUMS.txt")
                        || a.name.eq_ignore_ascii_case("SHA256SUMS")
                })
            })
            .ok_or(NO_HASH)?;
        if asset.size == 0 || asset.size > MAX_MANIFEST {
            return Err(NO_HASH.into());
        }
        Some(asset.clone())
    };
    Ok(Some(Update {
        version: version.to_string(),
        notes: release
            .body
            .unwrap_or_default()
            .trim()
            .chars()
            .take(16_384)
            .collect(),
        package,
        checksum,
    }))
}

fn parse_hash(value: &str) -> Result<String, String> {
    if value.len() != 64 || !value.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(NO_HASH.into());
    }
    Ok(value.to_ascii_lowercase())
}

fn parse_digest(value: &str) -> Result<String, String> {
    parse_hash(value.strip_prefix("sha256:").ok_or(NO_HASH)?)
}

fn manifest_hash(text: &str, name: &str, dedicated: bool) -> Result<String, String> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if dedicated && text.split_whitespace().count() == 1 {
        return parse_hash(text);
    }
    let mut matches = text.lines().filter_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then_some(hash)
    });
    let hash = parse_hash(matches.next().ok_or(NO_HASH)?)?;
    if matches.next().is_some() {
        return Err(NO_HASH.into());
    }
    Ok(hash)
}

async fn get(client: &Client, url: &str, seconds: u64) -> Result<Response, String> {
    let response = client
        .get(url)
        .header("User-Agent", "vasyan-desktop")
        .timeout(Duration::from_secs(seconds))
        .send()
        .await
        .map_err(|_| NETWORK)?;
    if !response.status().is_success() {
        return Err(match response.status().as_u16() {
            403 | 429 => "GitHub временно ограничил запросы. Попробуйте позже.".into(),
            code => format!("Не удалось получить обновление от GitHub (HTTP {code})."),
        });
    }
    // Never use a release-supplied URL, nor a cross-repository redirect for metadata.
    let final_url = response.url();
    let allowed = if url.starts_with(API) {
        final_url.as_str() == url
    } else {
        final_url.as_str() == url
            || matches!(
                final_url.host_str(),
                Some(
                    "release-assets.githubusercontent.com"
                        | "objects.githubusercontent.com"
                        | "github-releases.githubusercontent.com"
                )
            )
    };
    if !allowed || final_url.scheme() != "https" {
        return Err("Не удалось подтвердить источник обновления.".into());
    }
    Ok(response)
}

async fn read_bounded(
    mut response: Response,
    limit: u64,
    mut on_bytes: impl FnMut(u64),
) -> Result<Vec<u8>, String> {
    if response.content_length().is_some_and(|len| len > limit) {
        return Err(BAD_PACKAGE.into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
        if bytes.len() + chunk.len() > limit as usize {
            return Err(BAD_PACKAGE.into());
        }
        bytes.extend_from_slice(&chunk);
        on_bytes(bytes.len() as u64);
    }
    Ok(bytes)
}

pub async fn check(
    client: &Client,
    current: &str,
    channel: UpdateChannel,
) -> Result<Option<Update>, String> {
    let response = get(client, &format!("{API}?per_page=100"), 10).await?;
    let bytes = read_bounded(response, 8 * 1024 * 1024, |_| {}).await?;
    let releases = serde_json::from_slice(&bytes)
        .map_err(|_| "Не удалось прочитать список выпусков GitHub.")?;
    select(releases, current, channel, std::env::consts::ARCH)
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

async fn download(
    client: &Client,
    version: &str,
    asset: &Asset,
    timeout: u64,
    progress: impl FnMut(u64),
) -> Result<Vec<u8>, String> {
    let url = format!("{PACKAGES}/{PREFIX}{version}/{}", asset.name);
    let response = get(client, &url, timeout).await?;
    let bytes = read_bounded(response, asset.size, progress).await?;
    if bytes.len() as u64 != asset.size {
        return Err("Загрузка прервалась. Попробуйте ещё раз.".into());
    }
    Ok(bytes)
}

#[cfg(windows)]
async fn unpack(zip: Vec<u8>) -> Result<Vec<u8>, String> {
    use async_zip::base::read::mem::ZipFileReader;
    let archive = ZipFileReader::new(zip).await.map_err(|_| BAD_PACKAGE)?;
    let [entry] = archive.file().entries() else {
        return Err(BAD_PACKAGE.into());
    };
    if entry.filename().as_str().ok() != Some("vasyan-gpui.exe")
        || !(1..=MAX_PACKAGE).contains(&entry.uncompressed_size())
    {
        return Err(BAD_PACKAGE.into());
    }
    // No archive path is ever passed to the filesystem. Cap actual decoded bytes, too.
    let mut reader = archive
        .reader_with_entry(0)
        .await
        .map_err(|_| BAD_PACKAGE)?;
    let mut data = Vec::new();
    (&mut reader)
        .take(entry.uncompressed_size() + 1)
        .read_to_end(&mut data)
        .await
        .map_err(|_| BAD_PACKAGE)?;
    if data.len() as u64 != entry.uncompressed_size() || reader.compute_hash() != entry.crc32() {
        return Err(BAD_PACKAGE.into());
    }
    Ok(data)
}

#[cfg(windows)]
fn validate_pe(bytes: &[u8], arch: &str) -> Result<(), String> {
    let machine = match arch {
        "x86_64" => 0x8664u16,
        "aarch64" => 0xaa64u16,
        _ => return Err(BAD_PACKAGE.into()),
    };
    if !bytes.starts_with(b"MZ") || bytes.len() < 64 {
        return Err(BAD_PACKAGE.into());
    }
    let offset = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
    let header = bytes
        .get(offset..)
        .filter(|b| b.len() >= 26)
        .ok_or(BAD_PACKAGE)?;
    let flags = u16::from_le_bytes([header[22], header[23]]);
    if &header[..4] != b"PE\0\0"
        || header[4..6] != machine.to_le_bytes()
        || header[24..26] != 0x20bu16.to_le_bytes()
        || flags & 0x2002 != 2
    {
        return Err(BAD_PACKAGE.into());
    }
    Ok(())
}

/// Only this module can construct an executable eligible for installation.
#[cfg(windows)]
pub struct VerifiedExe(Vec<u8>);

#[cfg(windows)]
async fn verify(bytes: Vec<u8>, expected: &str, zipped: bool) -> Result<VerifiedExe, String> {
    if hash(&bytes) != expected {
        return Err(BAD_HASH.into());
    }
    let exe = if zipped { unpack(bytes).await? } else { bytes };
    validate_pe(&exe, std::env::consts::ARCH)?;
    Ok(VerifiedExe(exe))
}

#[cfg(windows)]
pub type VerifiedPackage = VerifiedExe;
#[cfg(target_os = "macos")]
pub struct VerifiedPackage {
    files: Vec<(&'static str, Vec<u8>)>,
    version: String,
}

pub async fn fetch(
    client: &Client,
    update: &Update,
    mut progress: impl FnMut(u8),
) -> Result<VerifiedPackage, String> {
    let package = &update.package;
    let expected = if let Some(manifest) = &update.checksum {
        let data = download(client, &update.version, manifest, 10, |_| {}).await?;
        if let Some(digest) = &manifest.digest {
            if hash(&data) != parse_digest(digest)? {
                return Err(BAD_HASH.into());
            }
        }
        manifest_hash(
            std::str::from_utf8(&data).map_err(|_| NO_HASH)?,
            &package.name,
            manifest.name.to_ascii_lowercase().ends_with(".sha256"),
        )?
    } else {
        parse_digest(package.digest.as_deref().ok_or(NO_HASH)?)?
    };
    let mut last = 0;
    let bytes = download(client, &update.version, package, 180, |len| {
        let percent = (len * 100 / package.size) as u8;
        if percent != last {
            last = percent;
            progress(percent);
        }
    })
    .await?;
    #[cfg(target_os = "macos")]
    return install::verify(bytes, &expected, &update.version).await;
    #[cfg(windows)]
    verify(
        bytes,
        &expected,
        package.name.to_ascii_lowercase().ends_with(".zip"),
    )
    .await
}
