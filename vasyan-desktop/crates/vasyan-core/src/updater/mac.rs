use super::*;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::{Command, Stdio}};

const FILES: [&str; 4] = [
    "MacOS/vasyan", "Info.plist", "Resources/AppIcon.icns", "_CodeSignature/CodeResources",
];
const IO: &str = "Не удалось записать обновление. Переместите vasyan в доступную для записи папку «Программы» и проверьте свободное место.";
const SIGNATURE: &str = "Не удалось проверить подпись приложения для Mac.";

// Never extract archive-supplied paths, permissions, symlinks or AppleDouble metadata.
pub(super) async fn verify(bytes: Vec<u8>, expected: &str, version: &str) -> Result<VerifiedPackage, String> {
    use async_zip::base::read::mem::ZipFileReader;
    if hash(&bytes) != expected { return Err(BAD_HASH.into()); }
    let archive = ZipFileReader::new(bytes).await.map_err(|_| BAD_PACKAGE)?;
    let mut files = Vec::new();
    let mut remaining = MAX_PACKAGE;
    for (i, entry) in archive.file().entries().iter().enumerate() {
        let path = entry.filename().as_str().map_err(|_| BAD_PACKAGE)?;
        if path.ends_with('/') || path.rsplit('/').next().is_some_and(|s| s.starts_with("._")) { continue; }
        let name = path.strip_prefix("vasyan.app/Contents/").ok_or(BAD_PACKAGE)?;
        let name = *FILES.iter().find(|&&file| file == name).ok_or(BAD_PACKAGE)?;
        let size = entry.uncompressed_size();
        if files.iter().any(|(file,_)| *file == name) || !(1..=remaining).contains(&size) {
            return Err(BAD_PACKAGE.into());
        }
        remaining -= size;
        let mut reader = archive.reader_with_entry(i).await.map_err(|_| BAD_PACKAGE)?;
        let mut data = Vec::new();
        (&mut reader).take(size+1).read_to_end(&mut data).await.map_err(|_| BAD_PACKAGE)?;
        if data.len() as u64 != size || reader.compute_hash() != entry.crc32() { return Err(BAD_PACKAGE.into()); }
        files.push((name,data));
    }
    if files.len() != FILES.len() { return Err(BAD_PACKAGE.into()); }
    Ok(VerifiedPackage { files, version: version.into() })
}

fn plist(app: &Path, key: &str) -> Result<String, String> {
    let output = Command::new("/usr/bin/plutil").args(["-extract",key,"raw","-o","-"])
        .arg(app.join("Contents/Info.plist")).output().map_err(|_| BAD_PACKAGE)?;
    if !output.status.success() { return Err(BAD_PACKAGE.into()); }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn check_signature(current: &Path, next: &Path) -> Result<(), String> {
    let info = Command::new("/usr/bin/codesign").args(["-dv","--verbose=4"]).arg(current)
        .output().map_err(|_| SIGNATURE)?;
    if !info.status.success() { return Err(SIGNATURE.into()); }
    let details = String::from_utf8_lossy(&info.stderr);
    let mut check = Command::new("/usr/bin/codesign");
    check.args(["--verify","--strict","--deep"]);
    // Developer ID installations must never silently downgrade to a local signature.
    if !details.lines().any(|line| line == "Signature=adhoc") {
        let team = details.lines().find_map(|s| s.strip_prefix("TeamIdentifier="))
            .filter(|s| s.len() == 10 && s.bytes().all(|c| c.is_ascii_alphanumeric())).ok_or(SIGNATURE)?;
        check.arg("-R").arg(format!(r#"anchor apple generic and certificate leaf[subject.OU] = "{team}" and identifier "app.vasyan.desktop""#));
    }
    if !check.arg(next).status().is_ok_and(|s| s.success()) { return Err(SIGNATURE.into()); }
    Ok(())
}

fn stage(current: &Path, next: &Path, package: VerifiedPackage) -> Result<(), String> {
    for (name, data) in package.files {
        let path = next.join("Contents").join(name);
        fs::create_dir_all(path.parent().unwrap()).map_err(|_| IO)?;
        fs::write(&path, data).map_err(|_| IO)?;
        if name == FILES[0] { fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|_| IO)?; }
    }
    if plist(next,"CFBundleIdentifier")? != "app.vasyan.desktop" ||
       plist(next,"CFBundleExecutable")? != "vasyan" ||
       plist(next,"CFBundleShortVersionString")? != package.version {
        return Err(BAD_PACKAGE.into());
    }
    let arch = if cfg!(target_arch="aarch64") { "arm64" } else { "x86_64" };
    if !Command::new("/usr/bin/lipo").arg(next.join("Contents/MacOS/vasyan")).args(["-verify_arch",arch])
        .status().is_ok_and(|s| s.success()) { return Err(BAD_PACKAGE.into()); }
    check_signature(current,next)
}

pub fn prepare_restart(package: VerifiedPackage) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|_| IO)?;
    let app = exe.ancestors().nth(3).filter(|p| p.extension().is_some_and(|ext| ext=="app")
        && p.join("Contents/MacOS/vasyan") == exe)
        .ok_or("Для установки запустите vasyan.app из папки «Программы».")?;
    if plist(app,"CFBundleIdentifier")? != "app.vasyan.desktop" { return Err(BAD_PACKAGE.into()); }
    let dir = tempfile::Builder::new().prefix(".vasyan-update-").tempdir_in(app.parent().ok_or(IO)?).map_err(|_| IO)?;
    fs::set_permissions(dir.path(),fs::Permissions::from_mode(0o700)).map_err(|_| IO)?;
    stage(app, &dir.path().join("vasyan.app"), package)?;
    let mut helper = Command::new("/bin/bash").args(["-c",include_str!("replace-mac.sh"),"vasyan-update"])
        .arg(app).arg(dir.path()).arg(std::process::id().to_string())
        .env_remove("BASH_ENV").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .current_dir("/").spawn().map_err(|_| IO)?;
    for _ in 0..100 {
        if helper.try_wait().map_err(|_| IO)?.is_some() { return Err(IO.into()); }
        if dir.path().join("ready").is_file() { let _ = dir.keep(); return Ok(()); }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = helper.kill();
    Err(IO.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use UpdateChannel::{Beta, Stable};

    fn release(tag: &str, file: &str) -> Release {
        Release { tag_name: tag.into(), draft: false, prerelease: false, body: None,
            assets: vec![Asset { name: file.into(), size: 12, digest: Some(format!("sha256:{}", hash(b"test"))) }] }
    }

    #[test]
    fn mac_channels_and_architecture() {
        let releases = || vec![
            release("win-v9.0.0", "Vasyan-9.0.0-macos-arm64.zip"),
            release("macos-v5.0.0", "Vasyan-5.0.0-macos-x86_64.zip"),
            release("macos-v4.0.0", "Vasyan-4.0.0-win-arm64.zip"),
            release("macos-v3.0.0-beta.1", "Vasyan-3.0.0-beta.1-macos-arm64.zip"),
            release("macos-v2.0.0", "Vasyan-2.0.0-macos-arm64.zip"),
        ];
        assert_eq!(select(releases(),"1.0.0",Stable,"aarch64").unwrap().unwrap().version,"2.0.0");
        assert_eq!(select(releases(),"1.0.0",Beta,"aarch64").unwrap().unwrap().version,"3.0.0-beta.1");
        assert!(select(releases(),"2.0.0",Stable,"aarch64").unwrap().is_none());
        let mut r = release("macos-v2.0.0","Vasyan-2.0.0-macos-arm64.zip");
        r.assets[0].digest = None;
        assert_eq!(select(vec![r],"1.0.0",Stable,"aarch64").unwrap_err(),NO_HASH);
    }

    #[tokio::test]
    async fn rejects_invalid_mac_archive() {
        use async_zip::{base::write::ZipFileWriter, Compression, ZipEntryBuilder};
        for extra in ["../../escape", "MacOS/vasyan", "extra"] {
            let mut writer = ZipFileWriter::new(Vec::new());
            for name in FILES.into_iter().chain([extra]) {
                let name = format!("vasyan.app/Contents/{name}");
                writer.write_entry_whole(ZipEntryBuilder::new(name.into(), Compression::Deflate), b"test").await.unwrap();
            }
            let bytes = writer.close().await.unwrap();
            assert!(matches!(verify(bytes.clone(),"bad","1.0.0").await,Err(e) if e == BAD_HASH));
            let digest = hash(&bytes);
            assert!(matches!(verify(bytes,&digest,"1.0.0").await,Err(e) if e == BAD_PACKAGE));
        }
    }

    #[test]
    fn helper_replaces_or_restores() {
        for success in [true,false] {
            let temp = tempfile::tempdir().unwrap();
            let current = temp.path().join("Old vasyan.app");
            let work = temp.path().join(".vasyan-update-test");
            let new = work.join("vasyan.app");
            let exe = "Contents/MacOS/vasyan";
            for (app, script) in [(&current,"exit 0"),(&new, if success { "echo vasyan-window-ready; sleep 1" } else { "exit 1" })] {
                fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
                fs::write(app.join(exe),format!("#!/bin/bash\n{script}\n")).unwrap();
                fs::set_permissions(app.join(exe),fs::Permissions::from_mode(0o755)).unwrap();
            }
            let result = Command::new("/bin/bash").args(["-c",include_str!("replace-mac.sh"),"test"])
                .arg(&current).arg(&work).arg("99999999").status().unwrap();
            assert_eq!(result.success(),success);
            assert_eq!(fs::read_to_string(current.join(exe)).unwrap().contains("exit 0"),!success);
        }
    }

    #[tokio::test]
    #[ignore = "requires a packaged macOS build"]
    async fn packaged_application() {
        let path = std::env::var("VASYAN_PACKAGE").unwrap();
        let version = std::env::var("VASYAN_VERSION").unwrap();
        let bytes = fs::read(&path).unwrap();
        let digest = hash(&bytes);
        let package = verify(bytes,&digest,&version).await.unwrap();
        let temp = tempfile::tempdir().unwrap();
        let current = temp.path().join("current");
        assert!(Command::new("/usr/bin/ditto").args(["-x","-k",&path]).arg(&current).status().unwrap().success());
        stage(&current.join("vasyan.app"), &temp.path().join("vasyan.app"), package).unwrap();
    }
}
