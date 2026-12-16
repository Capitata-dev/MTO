//! インストール・更新・アンインストールの中身。画面からは切り離してあり、進み具合を `progress` で知らせる。
//!
//! `MTO_SETUP_TEST_ROOT` を決めておくと、置き場所をすべてそのフォルダーの中に移し、
//! レジストリは `HKCU\Software\MTO-setup-test` に書き、サービスとほかのプロセスには触れない。
use crate::payload::{Broken, Payload};
use serde::Serialize;
use std::io::{self, Read};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

const APP_EXE: &str = "music-take-out.exe";
const UNINSTALL_EXE: &str = "uninstall.exe";
const SERVICE_APP: &str = "MusicTakeOut";
const AUMID: &str = "dev.capitata.musictakeout";
const NO_WINDOW: u32 = 0x0800_0000;

/// 書き出すもの（`%LOCALAPPDATA%\MusicTakeOut` からの相対）。
const EXPORT: &[&str] = &[
    "settings.json",
    "playlists.json",
    "identity.json",
    "overrides.json",
    "manifests",
    "cache/covers/custom",
];
/// 消すもの。ほかのファイル（自分で置いたものなど）は残し、フォルダーが空になったときだけフォルダーも消す。
const DATA: &[&str] = &[
    "settings.json",
    "playlists.json",
    "identity.json",
    "overrides.json",
    "library-cache.json",
    "manifests",
    "cache",
];

pub struct Paths {
    pub test: bool,
    pub program: PathBuf,
    pub start_menu: PathBuf,
    pub data: PathBuf,
    pub webview: PathBuf,
    pub export: PathBuf,
    reg_base: String,
}

impl Default for Paths {
    fn default() -> Self {
        Self::new()
    }
}

impl Paths {
    pub fn new() -> Paths {
        let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
        if let Some(root) = env("MTO_SETUP_TEST_ROOT") {
            return Paths::under(&root);
        }
        let program_files = env("ProgramW6432")
            .or_else(|| env("ProgramFiles"))
            .unwrap_or_else(|| "C:\\Program Files".into());
        let program_data = env("ProgramData").unwrap_or_else(|| "C:\\ProgramData".into());
        let local = env("LOCALAPPDATA").unwrap_or_default();
        Paths {
            test: false,
            program: program_files.join("Music Take-Out"),
            start_menu: program_data
                .join("Microsoft\\Windows\\Start Menu\\Programs\\Music Take-Out.lnk"),
            data: local.join("MusicTakeOut"),
            webview: local.join(AUMID),
            export: documents().join("Music Take-Out"),
            reg_base: "Software".into(),
        }
    }

    /// 試すとき：置き場所をすべて `root` の中に移す。レジストリは `HKCU\Software\MTO-setup-test\<root の名前>`。
    pub fn under(root: &Path) -> Paths {
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Paths {
            test: true,
            program: root.join("Program Files").join("Music Take-Out"),
            start_menu: root.join("Start Menu").join("Music Take-Out.lnk"),
            data: root.join("Local").join("MusicTakeOut"),
            webview: root.join("Local").join(AUMID),
            export: root.join("Documents").join("Music Take-Out"),
            reg_base: format!("Software\\MTO-setup-test\\{name}"),
        }
    }

    /// アプリの登録を置くところ（試すときは HKCU）。
    fn reg_local(&self) -> winreg::HKEY {
        if self.test {
            HKEY_CURRENT_USER
        } else {
            HKEY_LOCAL_MACHINE
        }
    }

    fn uninstall_key(&self) -> String {
        format!(
            "{}\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Music Take-Out",
            self.reg_base
        )
    }

    /// 前の NSIS のインストーラーが置いていたキー。
    fn vendor_key(&self) -> String {
        format!("{}\\Capitata\\Music Take-Out", self.reg_base)
    }

    pub fn installed_version(&self) -> Option<String> {
        RegKey::predef(self.reg_local())
            .open_subkey(self.uninstall_key())
            .ok()?
            .get_value("DisplayVersion")
            .ok()
    }

    pub fn app_exe(&self) -> PathBuf {
        self.program.join(APP_EXE)
    }

    pub fn uninstaller(&self) -> PathBuf {
        self.program.join(UNINSTALL_EXE)
    }
}

/// うまくいかなかったこと。画面に出す。
#[derive(Debug, Serialize)]
pub struct Failure {
    pub path: Option<String>,
    pub detail: String,
    /// セットアップのファイルが壊れている。
    pub broken: bool,
}

fn fail(path: Option<&Path>, e: io::Error) -> Failure {
    let broken = e.get_ref().is_some_and(|i| i.is::<Broken>());
    Failure {
        path: path.map(|p| p.display().to_string()),
        detail: e.to_string(),
        broken,
    }
}

pub type Progress<'a> = &'a mut dyn FnMut(&'static str, f64);

pub fn install(
    paths: &Paths,
    payload: &Payload,
    own_exe: &Path,
    progress: Progress,
) -> Result<(), Failure> {
    let total = payload.total_size().max(1) as f64;
    let mut done = 0u64;
    progress("verify", 0.0);
    payload
        .verify(&mut |n| {
            done += n;
            progress("verify", 0.3 * done as f64 / total);
        })
        .map_err(|e| fail(None, e))?;

    progress("close", 0.3);
    close_app(paths);
    stop_service(paths);

    let mut done = 0u64;
    for entry in &payload.index.files {
        let step = if entry.path.starts_with("ffmpeg/") {
            "ffmpeg"
        } else {
            "app"
        };
        let dest = paths.program.join(entry.path.replace('/', "\\"));
        let mut write = || -> io::Result<()> {
            std::fs::create_dir_all(dest.parent().unwrap())?;
            let tmp = dest.with_extension("new");
            let mut f = io::BufWriter::new(std::fs::File::create(&tmp)?);
            payload.extract(entry, &mut f, &mut |n| {
                done += n;
                progress(step, 0.3 + 0.6 * done as f64 / total);
            })?;
            f.into_inner().map_err(|e| e.into_error())?.sync_all()?;
            std::fs::rename(&tmp, &dest)
        };
        write().map_err(|e| fail(Some(&dest), e))?;
    }

    progress("service", 0.92);
    if !paths.test {
        // MTO Link を使わないなら要らないので、入らなくても止めない（前のインストーラーと同じ）。
        let swap = paths.program.join("winusb-swap\\winusb-swap.exe");
        let _ = hidden(&swap)
            .args(["install", "--app", SERVICE_APP, "--allow"])
            .arg(paths.app_exe())
            .status();
    }

    progress("start", 0.96);
    let uninstaller = paths.uninstaller();
    copy_stub(own_exe, payload.stub_len, &uninstaller).map_err(|e| fail(Some(&uninstaller), e))?;
    shortcut(&paths.start_menu, &paths.app_exe(), &paths.program)
        .map_err(|e| fail(Some(&paths.start_menu), e))?;
    register(paths, &payload.index.version, total as u64).map_err(|e| fail(None, e))?;
    progress("start", 1.0);
    Ok(())
}

/// アンインストールする。書き出したときは、書き出した先を返す。
pub fn uninstall(
    paths: &Paths,
    export: bool,
    progress: Progress,
) -> Result<Option<PathBuf>, Failure> {
    let mut exported = None;
    if export {
        progress("export", 0.0);
        let mut any = false;
        for rel in EXPORT {
            let from = paths.data.join(rel.replace('/', "\\"));
            if from.exists() {
                let to = paths.export.join(rel.replace('/', "\\"));
                copy_all(&from, &to).map_err(|e| fail(Some(&to), e))?;
                any = true;
            }
        }
        if any {
            exported = Some(paths.export.clone());
        }
    }

    progress("service", 0.25);
    close_app(paths);
    let swap = paths.program.join("winusb-swap\\winusb-swap.exe");
    if !paths.test && swap.is_file() {
        let _ = hidden(&swap)
            .args(["uninstall", "--app", SERVICE_APP])
            .status();
    }

    progress("app", 0.5);
    let _ = std::fs::remove_file(&paths.start_menu);
    if paths.program.exists() {
        remove_dir_retry(&paths.program).map_err(|e| fail(Some(&paths.program), e))?;
    }
    let local = RegKey::predef(paths.reg_local());
    let _ = local.delete_subkey_all(paths.uninstall_key());
    forget_vendor(paths);

    progress("data", 0.75);
    for rel in DATA {
        let p = paths.data.join(rel);
        if p.is_dir() {
            std::fs::remove_dir_all(&p).map_err(|e| fail(Some(&p), e))?;
        }
        // .bak や .tmp も一緒に。
        if let Ok(list) = std::fs::read_dir(&paths.data) {
            for f in list.flatten() {
                if f.file_name().to_string_lossy().starts_with(rel) && f.path().is_file() {
                    std::fs::remove_file(f.path()).map_err(|e| fail(Some(&f.path()), e))?;
                }
            }
        }
    }
    let _ = std::fs::remove_dir(&paths.data);
    let _ = std::fs::remove_dir_all(&paths.webview);
    if !paths.test {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(format!("Software\\Classes\\AppUserModelId\\{AUMID}"));
        // 「Windows の起動時に開く」。
        if let Ok(run) = hkcu.open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            winreg::enums::KEY_SET_VALUE,
        ) {
            let _ = run.delete_value("Music Take-Out");
        }
    }
    progress("data", 1.0);
    Ok(exported)
}

/// 動いている Music Take-Out を閉じる。閉じなければ止める。
/// 通知領域だけで動いているとウィンドウがないので、まず `--quit` で終了を頼む
/// （同期中なら中断して、書き終えるのを待ってから終わる）。
fn close_app(paths: &Paths) {
    if paths.test || !running() {
        return;
    }
    let exe = paths.app_exe();
    if exe.is_file() {
        let _ = hidden(&exe).arg("--quit").status();
        for _ in 0..150 {
            std::thread::sleep(Duration::from_millis(100));
            if !running() {
                return;
            }
        }
    }
    let _ = hidden("taskkill.exe").args(["/IM", APP_EXE]).status();
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        if !running() {
            return;
        }
    }
    let _ = hidden("taskkill.exe").args(["/F", "/IM", APP_EXE]).status();
    std::thread::sleep(Duration::from_millis(500));
}

fn running() -> bool {
    hidden("tasklist.exe")
        .args(["/FI", &format!("IMAGENAME eq {APP_EXE}"), "/NH"])
        .output()
        .is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains(APP_EXE)
        })
}

/// MTO Link のサービスを止める（止めないとファイルを置き換えられない）。
fn stop_service(paths: &Paths) {
    if paths.test {
        return;
    }
    let name = format!("winusb-swap-{SERVICE_APP}");
    if hidden("sc.exe")
        .args(["stop", &name])
        .status()
        .is_ok_and(|s| s.success())
    {
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn hidden(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.creation_flags(NO_WINDOW);
    c
}

/// 自分の本体（後ろの中身を除いた部分）をアンインストーラーとして置く。
fn copy_stub(own: &Path, len: u64, to: &Path) -> io::Result<()> {
    let mut r = std::fs::File::open(own)?.take(len);
    let mut w = std::fs::File::create(to)?;
    io::copy(&mut r, &mut w)?;
    Ok(())
}

fn shortcut(lnk: &Path, target: &Path, dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(lnk.parent().unwrap())?;
    let ps = "$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:MTO_LNK); \
              $s.TargetPath = $env:MTO_TARGET; $s.WorkingDirectory = $env:MTO_DIR; $s.Save()";
    let status = hidden("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            ps,
        ])
        .env("MTO_LNK", lnk)
        .env("MTO_TARGET", target)
        .env("MTO_DIR", dir)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("powershell: {status}")))
    }
}

fn register(paths: &Paths, version: &str, size: u64) -> io::Result<()> {
    let (key, _) = RegKey::predef(paths.reg_local()).create_subkey(paths.uninstall_key())?;
    let exe = paths.app_exe().display().to_string();
    key.set_value("DisplayName", &"Music Take-Out")?;
    key.set_value("DisplayIcon", &format!("\"{exe}\""))?;
    key.set_value("DisplayVersion", &version)?;
    key.set_value("Publisher", &"Capitata")?;
    key.set_value("InstallLocation", &paths.program.display().to_string())?;
    key.set_value(
        "UninstallString",
        &format!("\"{}\"", paths.uninstaller().display()),
    )?;
    key.set_value("URLInfoAbout", &"https://capitata.dev")?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    key.set_value("EstimatedSize", &((size / 1024) as u32))?;
    let _ = key.delete_value("MainBinaryName");
    let _ = key.delete_value("URLUpdateInfo");
    let _ = key.delete_value("HelpLink");
    forget_vendor(paths);
    Ok(())
}

fn forget_vendor(paths: &Paths) {
    for root in [paths.reg_local(), HKEY_CURRENT_USER] {
        let r = RegKey::predef(root);
        let _ = r.delete_subkey_all(paths.vendor_key());
        // 空になったときだけ消える。
        let _ = r.delete_subkey(format!("{}\\Capitata", paths.reg_base));
    }
}

fn copy_all(from: &Path, to: &Path) -> io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            copy_all(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::create_dir_all(to.parent().unwrap())?;
        std::fs::copy(from, to).map(|_| ())
    }
}

/// 閉じたばかりのプロセスがファイルを離すまで、少し待ちながら消す。
fn remove_dir_retry(dir: &Path) -> io::Result<()> {
    let mut last = Ok(());
    for _ in 0..10 {
        last = std::fs::remove_dir_all(dir);
        if last.is_ok() || !dir.exists() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    last
}

fn documents() -> PathBuf {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None) {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            if !s.is_empty() {
                return PathBuf::from(s);
            }
        }
    }
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Documents")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_update_uninstall() {
        let root = std::env::temp_dir().join(format!("mto-setup-work-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src = root.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let stub = src.join("stub.exe");
        std::fs::write(&stub, b"MZ stub").unwrap();
        std::fs::write(src.join("app.exe"), b"app v1").unwrap();
        std::fs::write(src.join("ffmpeg.exe"), b"ffmpeg".repeat(1000)).unwrap();
        let setup = src.join("setup.exe");
        let files = [
            (src.join("app.exe"), APP_EXE.to_string()),
            (src.join("ffmpeg.exe"), "ffmpeg/ffmpeg.exe".to_string()),
        ];
        crate::payload::pack(&stub, &setup, "1.0.0", &files, 5).unwrap();

        let paths = Paths::under(&root.join("sys"));
        assert_eq!(paths.installed_version(), None);
        let payload = Payload::open(&setup).unwrap().unwrap();
        let mut steps = Vec::new();
        install(&paths, &payload, &setup, &mut |s, p| steps.push((s, p))).unwrap();
        assert_eq!(std::fs::read(paths.app_exe()).unwrap(), b"app v1");
        assert_eq!(std::fs::read(paths.uninstaller()).unwrap(), b"MZ stub");
        assert!(paths.program.join("ffmpeg\\ffmpeg.exe").is_file());
        assert!(paths.start_menu.is_file());
        assert_eq!(paths.installed_version().as_deref(), Some("1.0.0"));
        assert!(steps.iter().any(|(s, _)| *s == "ffmpeg"));
        assert!(steps.windows(2).all(|w| w[0].1 <= w[1].1));
        assert_eq!(steps.last().unwrap().1, 1.0);

        // 更新：入れ替わり、版が変わる。
        std::fs::write(src.join("app.exe"), b"app v2").unwrap();
        crate::payload::pack(&stub, &setup, "1.1.0", &files, 5).unwrap();
        let payload = Payload::open(&setup).unwrap().unwrap();
        install(&paths, &payload, &setup, &mut |_, _| {}).unwrap();
        assert_eq!(std::fs::read(paths.app_exe()).unwrap(), b"app v2");
        assert_eq!(paths.installed_version().as_deref(), Some("1.1.0"));

        // アプリが置いたもの。自分で置いたもの（backup）は残す。
        std::fs::create_dir_all(paths.data.join("manifests")).unwrap();
        std::fs::create_dir_all(paths.data.join("cache\\covers\\custom")).unwrap();
        std::fs::create_dir_all(paths.data.join("backup")).unwrap();
        std::fs::write(paths.data.join("settings.json"), b"{}").unwrap();
        std::fs::write(paths.data.join("settings.json.bak"), b"{}").unwrap();
        std::fs::write(paths.data.join("identity.json"), b"{}").unwrap();
        std::fs::write(paths.data.join("library-cache.json"), b"{}").unwrap();
        std::fs::write(paths.data.join("manifests\\d.json"), b"{}").unwrap();
        std::fs::write(paths.data.join("cache\\covers\\custom\\1.jpg"), b"jpg").unwrap();
        std::fs::write(paths.data.join("cache\\covers\\2.jpg"), b"jpg").unwrap();
        std::fs::write(paths.data.join("backup\\x"), b"x").unwrap();
        std::fs::create_dir_all(&paths.webview).unwrap();

        let out = uninstall(&paths, true, &mut |_, _| {}).unwrap();
        assert_eq!(out.as_ref(), Some(&paths.export));
        assert!(paths.export.join("settings.json").is_file());
        assert!(paths.export.join("identity.json").is_file());
        assert!(paths.export.join("manifests\\d.json").is_file());
        assert!(paths.export.join("cache\\covers\\custom\\1.jpg").is_file());
        assert!(!paths.export.join("library-cache.json").exists());
        assert!(!paths.program.exists());
        assert!(!paths.start_menu.exists());
        assert!(!paths.webview.exists());
        assert_eq!(paths.installed_version(), None);
        let left: Vec<_> = std::fs::read_dir(&paths.data)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["backup"]);
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&paths.reg_base);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
