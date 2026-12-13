//! Music Take-Out のセットアップ。1 つの exe が、後ろにアプリ一式がつながっていればインストール
//! （入っていれば更新）、つながっていなければアンインストールをする。画面は WebView2 で
//! `apps/mto-app/ui/setup.html` を出す（アプリと同じ CSS と書体）。
//!
//! - `MTO_SETUP_DEV_URL=http://localhost:1420/setup.html`：画面を Vite から読む（作るとき）。
//! - `MTO_SETUP_TEST_ROOT=<フォルダー>`：置き場所をすべてそのフォルダーの中に移す（work.rs）。
#![windows_subsystem = "windows"]

use mto_setup::work;

use mto_setup::payload::Payload;
use serde::Deserialize;
use serde_json::json;
use std::borrow::Cow;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
use tao::window::{Icon, WindowBuilder};
use wry::http::{Request, Response};
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

include!(concat!(env!("OUT_DIR"), "/ui.rs"));

#[derive(Clone, PartialEq)]
enum Mode {
    Install,
    Update(String),
    Uninstall,
}

/// 画面から届くもの。
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
enum Cmd {
    Ready,
    Drag,
    Minimize,
    Close,
    Start {
        #[serde(default)]
        export: bool,
    },
    Finish {
        #[serde(default)]
        launch: bool,
    },
    OpenFolder,
}

enum Ev {
    Cmd(Cmd),
    /// 画面に渡すもの（JSON）。
    Js(serde_json::Value),
    Exported(PathBuf),
}

fn main() {
    let exe = std::env::current_exe().expect("current_exe");
    let relocated = std::env::args().any(|a| a == "--relocated");
    let paths = work::Paths::new();
    let payload = match Payload::open(&exe) {
        Ok(p) => p,
        Err(_) => {
            return message(if ja() {
                "セットアップのファイルが壊れています。ダウンロードし直してください。"
            } else {
                "Setup file is corrupted. Download it again."
            });
        }
    };
    let mode = match (&payload, paths.installed_version()) {
        (Some(_), Some(v)) => Mode::Update(v),
        (Some(_), None) => Mode::Install,
        (None, _) => Mode::Uninstall,
    };
    if mode == Mode::Uninstall && !relocated {
        // 入れたフォルダーの uninstall.exe として動いているときだけ。自分のいるフォルダーは消せないので、
        // 一時フォルダーに写してから、そちらを動かす。
        if !same_file(&exe, &paths.uninstaller()) {
            return message(if ja() {
                "Music Take-Out はインストールされていません。"
            } else {
                "Music Take-Out isn’t installed."
            });
        }
        let tmp = std::env::temp_dir().join(format!("mto-uninstall-{}.exe", std::process::id()));
        if std::fs::copy(&exe, &tmp).is_ok()
            && Command::new(&tmp).arg("--relocated").spawn().is_ok()
        {
            return;
        }
        return message(if ja() {
            "アンインストーラーを開始できません。"
        } else {
            "Uninstaller couldn’t start."
        });
    }
    run(exe, relocated, paths, payload, mode);
}

fn run(exe: PathBuf, relocated: bool, paths: work::Paths, payload: Option<Payload>, mode: Mode) {
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title(match (mode == Mode::Uninstall, ja()) {
            (true, true) => "Music Take-Out アンインストール",
            (true, false) => "Uninstall Music Take-Out",
            (false, true) => "Music Take-Out セットアップ",
            (false, false) => "Music Take-Out Setup",
        })
        .with_inner_size(LogicalSize::new(640.0, 440.0))
        .with_resizable(false)
        .with_maximizable(false)
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_window_icon(Icon::from_resource(1, None).ok())
        .build(&event_loop)
        .expect("window");

    let data_dir = std::env::temp_dir().join(format!("MusicTakeOutSetup-{}", std::process::id()));
    let mut ctx = WebContext::new(Some(data_dir.clone()));
    let url = std::env::var("MTO_SETUP_DEV_URL")
        .unwrap_or_else(|_| "http://mto.localhost/setup.html".into());
    let ipc = proxy.clone();
    let built = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url(url)
        .with_background_color((11, 11, 13, 255))
        .with_custom_protocol("mto".into(), |_, req| serve(&req))
        .with_ipc_handler(move |req: Request<String>| {
            if let Ok(cmd) = serde_json::from_str::<Cmd>(req.body()) {
                let _ = ipc.send_event(Ev::Cmd(cmd));
            }
        })
        .with_devtools(cfg!(debug_assertions))
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .build(&window);
    let mut webview = match built {
        Ok(w) => Some(w),
        Err(_) => {
            return message(if ja() {
                "Microsoft Edge WebView2 ランタイムが見つかりません。\nhttps://go.microsoft.com/fwlink/p/?LinkId=2124703 からインストールしてください。"
            } else {
                "Microsoft Edge WebView2 Runtime not found.\nInstall it from https://go.microsoft.com/fwlink/p/?LinkId=2124703"
            });
        }
    };

    let paths = Arc::new(paths);
    let working = Arc::new(AtomicBool::new(false));
    let mut payload = payload;
    let mut exported: Option<PathBuf> = None;

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let mut exit = false;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => exit = !working.load(Ordering::SeqCst),
            Event::UserEvent(Ev::Js(v)) => {
                if let Some(w) = &webview {
                    let _ = w.evaluate_script(&format!("window.__setup && window.__setup({v})"));
                }
            }
            Event::UserEvent(Ev::Exported(p)) => exported = Some(p),
            Event::UserEvent(Ev::Cmd(cmd)) => match test_log(cmd) {
                Cmd::Ready => {
                    let (name, old) = match &mode {
                        Mode::Install => ("install", None),
                        Mode::Update(v) => ("update", Some(v.clone())),
                        Mode::Uninstall => ("uninstall", None),
                    };
                    let version = payload
                        .as_ref()
                        .map(|p| p.index.version.clone())
                        .or_else(|| paths.installed_version());
                    let info = json!({ "type": "info", "mode": name, "version": version, "old": old,
                        "installDir": paths.program, "exportDir": paths.export });
                    let _ = proxy.send_event(Ev::Js(info));
                }
                Cmd::Drag => {
                    let _ = window.drag_window();
                }
                Cmd::Minimize => window.set_minimized(true),
                Cmd::Close => exit = !working.load(Ordering::SeqCst),
                Cmd::Start { export } => {
                    if !working.swap(true, Ordering::SeqCst) {
                        start(
                            &proxy,
                            &working,
                            &paths,
                            payload.take(),
                            &exe,
                            &mode,
                            export,
                        );
                    }
                }
                Cmd::Finish { launch } => {
                    if launch && mode != Mode::Uninstall && !paths.test {
                        // セットアップは管理者として動いているので、エクスプローラーから（ふつうの権限で）起動する。
                        let _ = Command::new("explorer.exe").arg(paths.app_exe()).spawn();
                    }
                    exit = !working.load(Ordering::SeqCst);
                }
                Cmd::OpenFolder => {
                    if let Some(p) = &exported {
                        let _ = Command::new("explorer.exe").arg(p).spawn();
                    }
                }
            },
            _ => {}
        }
        if exit {
            webview = None;
            clean_up(&data_dir, relocated.then_some(exe.as_path()));
            *flow = ControlFlow::Exit;
        }
    });
}

fn start(
    proxy: &EventLoopProxy<Ev>,
    working: &Arc<AtomicBool>,
    paths: &Arc<work::Paths>,
    payload: Option<Payload>,
    exe: &Path,
    mode: &Mode,
    export: bool,
) {
    let (proxy, working, paths, exe, mode) = (
        proxy.clone(),
        working.clone(),
        paths.clone(),
        exe.to_path_buf(),
        mode.clone(),
    );
    std::thread::spawn(move || {
        let mut last = ("", -1.0f64);
        let p2 = proxy.clone();
        let mut progress = |step: &'static str, p: f64| {
            if step != last.0 || p - last.1 >= 0.004 || p >= 1.0 {
                last = (step, p);
                let _ = p2.send_event(Ev::Js(json!({ "type": "progress", "step": step, "p": p })));
            }
        };
        let result = match (mode, payload) {
            (Mode::Uninstall, _) => work::uninstall(&paths, export, &mut progress).map(|e| {
                if let Some(e) = e {
                    let _ = proxy.send_event(Ev::Exported(e));
                    true
                } else {
                    false
                }
            }),
            (_, Some(payload)) => {
                work::install(&paths, &payload, &exe, &mut progress).map(|_| false)
            }
            (_, None) => Ok(false),
        };
        working.store(false, Ordering::SeqCst);
        let msg = match result {
            Ok(exported) => json!({ "type": "done", "exported": exported }),
            Err(f) => {
                json!({ "type": "error", "path": f.path, "detail": f.detail, "broken": f.broken })
            }
        };
        let _ = proxy.send_event(Ev::Js(msg));
    });
}

/// 試すとき（MTO_SETUP_TEST_ROOT）は、画面から届いたものを setup.log に書く。
fn test_log(cmd: Cmd) -> Cmd {
    use std::io::Write;
    let Some(root) = std::env::var_os("MTO_SETUP_TEST_ROOT") else {
        return cmd;
    };
    let name = match &cmd {
        Cmd::Ready => "ready",
        Cmd::Drag => "drag",
        Cmd::Minimize => "minimize",
        Cmd::Close => "close",
        Cmd::Start { .. } => "start",
        Cmd::Finish { .. } => "finish",
        Cmd::OpenFolder => "openFolder",
    };
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(Path::new(&root).join("setup.log"))
    {
        let _ = writeln!(f, "{name}");
    }
    cmd
}

/// 画面のファイルを返す（http://mto.localhost/...）。
fn serve(req: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = req.uri().path().trim_start_matches('/');
    let Some((_, body)) = UI.iter().find(|(name, _)| *name == path) else {
        return Response::builder()
            .status(404)
            .body(Cow::Borrowed(&b""[..]))
            .unwrap();
    };
    let mime = match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    };
    Response::builder()
        .header("Content-Type", mime)
        .body(Cow::Borrowed(*body))
        .unwrap()
}

/// WebView2 のデータと、一時フォルダーに写したアンインストーラーを、閉じたあとで消す。
fn clean_up(data_dir: &Path, self_copy: Option<&Path>) {
    let mut cmd = format!(
        "ping -n 3 127.0.0.1 >nul & rd /s /q \"{}\"",
        data_dir.display()
    );
    if let Some(exe) = self_copy {
        cmd.push_str(&format!(" & del /f /q \"{}\"", exe.display()));
    }
    let _ = Command::new("cmd.exe")
        .raw_arg(format!("/d /c \"{cmd}\""))
        .creation_flags(0x0800_0000)
        .spawn();
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Windows の表示の言語が日本語か（画面の側は navigator.language で同じように決める）。
fn ja() -> bool {
    use windows::Win32::Globalization::GetUserDefaultUILanguage;
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x11 }
}

fn message(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::HSTRING;
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from("Music Take-Out"),
            MB_OK | MB_ICONERROR,
        );
    }
}
