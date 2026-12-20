use super::{hash, VerifiedExe};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const HELPER: &str = include_str!("replace.ps1");
const IO_ERROR: &str =
    "Не удалось подготовить обновление. Проверьте свободное место и права на папку приложения.";

/// The helper only receives local paths and the digest of the verified EXE.
/// Wait for preflight before asking GPUI to close the current process.
pub fn prepare_restart(exe: VerifiedExe) -> Result<(), String> {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or(IO_ERROR)?
        .join("vasyan-rs")
        .join("updates");
    let target = std::env::current_exe().map_err(|_| IO_ERROR)?;
    launch(exe, root, target, std::process::id()).map(|_| ())
}

fn launch(
    exe: VerifiedExe,
    root: PathBuf,
    target: PathBuf,
    parent: u32,
) -> Result<std::process::Child, String> {
    fs::create_dir_all(&root).map_err(|_| IO_ERROR)?;
    let dir = tempfile::Builder::new()
        .prefix("install-")
        .tempdir_in(&root)
        .map_err(|_| IO_ERROR)?;
    let staged = dir.path().join("verified.exe");
    fs::write(&staged, &exe.0).map_err(|_| IO_ERROR)?;
    let powershell = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or(IO_ERROR)?
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    // Run the fixed, embedded program without generating shell code from release data.
    let mut child = Command::new(powershell)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            HELPER,
        ])
        .env("VASYAN_PARENT", parent.to_string())
        .env("VASYAN_TARGET", target)
        .env("VASYAN_STAGED", &staged)
        .env("VASYAN_HASH", hash(&exe.0))
        .current_dir(dir.path().parent().ok_or(IO_ERROR)?)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(if cfg!(test) {
            Stdio::inherit()
        } else {
            Stdio::null()
        })
        .spawn()
        .map_err(|_| "Не удалось запустить помощник обновления Windows.")?;
    let start = Instant::now();
    loop {
        if child.try_wait().map_err(|_| IO_ERROR)?.is_some() {
            return Err(IO_ERROR.into());
        }
        if dir.path().join("ready").is_file() {
            // The helper now owns the staging directory and will remove it.
            let _ = dir.keep();
            return Ok(child);
        }
        if start.elapsed() >= Duration::from_secs(20) {
            // No acknowledgement: never let the helper replace the executable.
            fs::write(dir.path().join("cancel"), []).map_err(|_| IO_ERROR)?;
            return Err("Помощник обновления не ответил. Приложение не изменено.".into());
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

#[test]
#[ignore = "Windows GUI integration test with temporary .NET Framework fixtures"]
fn replacement_and_rollback() {
    // All executables and data below are private test fixtures, including the
    // old player. No downloaded package or installed application is run.
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Музыка [test] & user's files");
    fs::create_dir(&dir).unwrap();
    let source = dir.join("fixture.cs");
    fs::write(&source, r#"
using System;
using System.IO;
using System.Windows.Forms;
class Fixture {
    [STAThread]
    static void Main(string[] args) {
        if(args.Length>0) {
            for(int i=0; i<600 && !File.Exists("exit"); i++) System.Threading.Thread.Sleep(50);
            return;
        }
#if CRASH
        Environment.Exit(7);
#else
        var f = new Form { Opacity=0 };
        var t = new Timer { Interval=3500 };
        t.Tick += (s,e) => f.Close();
        f.Shown += (s,e) => {
            File.WriteAllText("started",Environment.GetEnvironmentVariable("VASYAN_RESTORED") ?? "new");
            t.Start();
        };
        Application.Run(f);
#endif
    }
}"#).unwrap();
    let csc = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join(r"Microsoft.NET\Framework64\v4.0.30319\csc.exe");
    let build = |name: &str| {
        let out = dir.join(format!("{name}.exe"));
        let status = Command::new(&csc)
            .current_dir(&dir)
            .args(["/nologo", "/target:winexe", "/r:System.Windows.Forms.dll"])
            .arg(format!("/define:{name}"))
            .arg(format!("/out:{name}.exe"))
            .arg(&source)
            .status()
            .unwrap();
        assert!(status.success());
        fs::read(out).unwrap()
    };
    let old = build("OLD");
    let target = dir.join("vasyan-gpui.exe");
    let root = dir.join("updates");
    fs::write(dir.join("session.json"), b"keep").unwrap();
    for mode in ["NEW", "CRASH", "TAMPER"] {
        let new = build(mode);
        fs::write(&target, &old).unwrap();
        let mut parent = Command::new(&target)
            .current_dir(&dir)
            .arg("wait")
            .spawn()
            .unwrap();
        let mut helper = launch(
            VerifiedExe(new.clone()),
            root.clone(),
            target.clone(),
            parent.id(),
        )
        .unwrap();
        assert_eq!(hash(&fs::read(&target).unwrap()), hash(&old));
        if mode == "TAMPER" {
            let staged = fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|ext| ext == "new"))
                .unwrap();
            fs::write(staged, b"tampered").unwrap();
        }
        fs::write(dir.join("exit"), []).unwrap();
        parent.wait().unwrap();
        assert_eq!(helper.wait().unwrap().success(), mode == "NEW", "{mode}");
        let expected = if mode == "NEW" { &new } else { &old };
        assert_eq!(hash(&fs::read(&target).unwrap()), hash(expected), "{mode}");
        let started = dir.join("started");
        for _ in 0..50 {
            if started.is_file() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(
            fs::read_to_string(&started).unwrap(),
            if mode == "NEW" { "new" } else { "1" }
        );
        assert_eq!(fs::read(dir.join("session.json")).unwrap(), b"keep");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        std::thread::sleep(Duration::from_secs(4));
        fs::remove_file(started).unwrap();
        fs::remove_file(dir.join("exit")).unwrap();
    }
}
