use super::*;
use UpdateChannel::{Beta, Stable};

fn release(tag: &str, arch: &str) -> Release {
    let version = tag.strip_prefix("win-v").unwrap_or(tag);
    Release {
        tag_name: tag.into(),
        draft: false,
        prerelease: false,
        body: Some("Изменения".into()),
        assets: vec![Asset {
            name: format!("Vasyan-{version}-win-{arch}.zip"),
            size: 10,
            digest: Some(format!("sha256:{}", hash(b"payload"))),
        }],
    }
}

#[test]
fn filters_platforms_channels_and_versions() {
    let mut draft = release("win-v3.0.0", "x64");
    draft.draft = true;
    let mut preview = release("win-v0.3.0", "x64");
    preview.prerelease = true;
    let mut releases = vec![draft, preview];
    for tag in [
        "v2.0.0",
        "macos-v2.0.0",
        "ios-v2.0.0",
        "win-vnightly",
        "win-v0.4.0-alpha",
        "win-v0.4.0-beta.2",
        "win-v0.4.0-rc.1",
        "win-v0.2.1",
        "win-v0.2.1+build",
    ] {
        releases.push(release(tag, "x64"));
    }
    assert!(select(releases, "0.2.1", Stable, "x86_64")
        .unwrap()
        .is_none());
    let mut beta = release("win-v0.4.0-rc.1", "x64");
    beta.prerelease = true;
    let mut draft = release("win-v1.0.0", "x64");
    draft.draft = true;
    let found = select(vec![draft, beta], "0.2.1", Beta, "x86_64")
        .unwrap()
        .unwrap();
    assert_eq!(found.version, "0.4.0-rc.1");
    assert_eq!(found.notes, "Изменения");
    let found = select(
        vec![release("win-v0.10.0", "x64"), release("win-v0.9.9", "x64")],
        "0.9.0",
        Stable,
        "x86_64",
    )
    .unwrap()
    .unwrap();
    assert_eq!(found.version, "0.10.0");
}

#[test]
fn matches_architecture_and_rejects_ambiguous_names() {
    let mut r = release("win-v1.0.0", "x64");
    r.assets.push(Asset {
        name: "vasyan-gpui.exe".into(),
        ..r.assets[0].clone()
    });
    r.assets.push(Asset {
        name: "Vasyan-1.0.0-win-arm64.exe".into(),
        ..r.assets[0].clone()
    });
    let update = select(vec![r], "0.2.1", Stable, "aarch64")
        .unwrap()
        .unwrap();
    assert_eq!(update.package.name, "Vasyan-1.0.0-win-arm64.exe");
    assert!(select(
        vec![release("win-v1.0.0", "x64")],
        "0.2.1",
        Stable,
        "aarch64"
    )
    .unwrap()
    .is_none());
    assert!(select(vec![], "0.2.1", Stable, "i686").is_err());
}

#[test]
fn requires_a_valid_digest_or_an_exact_manifest_entry() {
    let mut r = release("win-v1.0.0", "x64");
    r.assets[0].digest = None;
    assert_eq!(
        select(vec![r], "0.2.1", Stable, "x86_64").unwrap_err(),
        NO_HASH
    );
    let mut r = release("win-v1.0.0", "x64");
    r.assets[0].digest = None;
    r.assets.push(Asset {
        name: "SHA256SUMS.txt".into(),
        size: 175,
        digest: None,
    });
    assert!(select(vec![r], "0.2.1", Stable, "x86_64")
        .unwrap()
        .unwrap()
        .checksum
        .is_some());
    let h = hash(b"payload");
    let file = "Vasyan-1.0.0-win-x64.zip";
    let lines = format!("\u{feff}{}  other.zip\r\n{h} *{file}\r\n", hash(b"other"));
    assert_eq!(manifest_hash(&lines, file, false).unwrap(), h);
    assert_eq!(manifest_hash(&h, file, true).unwrap(), h);
    assert!(manifest_hash(&h, file, false).is_err());
    assert!(manifest_hash(&lines, "x64.zip", false).is_err());
    assert!(manifest_hash(&format!("{lines}{h}  {file}"), file, false).is_err());
    assert!(parse_digest("sha256:abc").is_err());
}

async fn archive(name: &str, data: &[u8]) -> Vec<u8> {
    use async_zip::{base::write::ZipFileWriter, Compression, ZipEntryBuilder};
    let mut writer = ZipFileWriter::new(Vec::new());
    writer
        .write_entry_whole(
            ZipEntryBuilder::new(name.into(), Compression::Deflate),
            data,
        )
        .await
        .unwrap();
    writer.close().await.unwrap()
}

#[tokio::test]
async fn verifies_before_unpacking_and_checks_the_actual_executable() {
    let mut pe = vec![0u8; 256];
    pe[..2].copy_from_slice(b"MZ");
    pe[60] = 64;
    pe[64..68].copy_from_slice(b"PE\0\0");
    let arm = std::env::consts::ARCH == "aarch64";
    pe[68..70].copy_from_slice(&(if arm { 0xaa64u16 } else { 0x8664u16 }).to_le_bytes());
    pe[86] = 2;
    pe[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
    assert!(validate_pe(&pe, if arm { "x86_64" } else { "aarch64" }).is_err());
    let zip = archive("vasyan-gpui.exe", &pe).await;
    let expected = hash(&zip);
    let mut corrupted = zip.clone();
    corrupted[24] ^= 1;
    assert_eq!(
        verify(corrupted, &expected, true).await.err().unwrap(),
        BAD_HASH
    );
    assert_eq!(verify(zip, &expected, true).await.unwrap().0, pe);
    assert!(verify(pe.clone(), &hash(&pe), false).await.is_ok());
    assert!(unpack(archive("../vasyan-gpui.exe", &pe).await)
        .await
        .is_err());
    assert!(unpack(archive("installer.exe", &pe).await).await.is_err());
    assert!(verify(b"invalid".to_vec(), &hash(b"invalid"), false)
        .await
        .is_err());
}

#[tokio::test]
async fn interrupted_response_never_reaches_staging() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        let mut buf = [0; 1024];
        let _ = client.read(&mut buf).unwrap();
        client
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\npartial",
            )
            .unwrap();
    });
    let response = Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .get(url)
        .send()
        .await
        .unwrap();
    assert!(read_bounded(response, 1000, |_| {}).await.is_err());
    server.join().unwrap();
}

#[test]
fn preferences_survive_serialization_and_older_files_default_to_stable() {
    use crate::storage::AppSettings;
    let mut settings: AppSettings = serde_json::from_str(r#"{"volume":0.7}"#).unwrap();
    assert_eq!(settings.update_channel, Stable);
    assert_eq!(settings.dismissed_version, None);
    settings.update_channel = Beta;
    settings.dismissed_version = Some("1.2.3-beta.1".into());
    let saved: AppSettings =
        serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
    assert_eq!(saved.update_channel, Beta);
    assert_eq!(saved.dismissed_version, settings.dismissed_version);
    assert_eq!(saved.volume, 0.7);
}

#[tokio::test]
#[ignore = "Downloads a real Windows release from GitHub without running it"]
async fn live_github_package_verifies() {
    let client = crate::api::VasyanApi::new(None);
    let update = check(client.http(), "0.0.1", Beta).await.unwrap().unwrap();
    let mut progress = 0;
    let exe = fetch(client.http(), &update, |p| progress = p)
        .await
        .unwrap();
    assert_eq!(progress, 100);
    println!(
        "Verified {} ({} bytes unpacked)",
        update.package.name,
        exe.0.len()
    );
}
