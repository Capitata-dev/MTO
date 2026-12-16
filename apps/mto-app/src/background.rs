//! アプリの裏側：機器の抜き差しの見張り、つないだときの同期、同期待ちの列、Windows の通知、
//! 通知領域のアイコン、ウィンドウを閉じたあと、Windows の起動のとき。
//!
//! ウィンドウ（画面）がなくても動く。ウィンドウを閉じると画面は捨て、開くときに作り直す。
//! 画面は `bg_state` で今の様子を受け取り、`bg` の知らせで追いかける。同期の進み具合は、
//! これまでどおり `sync` の知らせでも届く（ここでも同じ形で集めておき、作り直した画面に渡す）。

use crate::{AppState, DeviceView, OutcomeView, SyncAlbumRow, SyncEvent, toast};
use mto_core::settings::BackgroundSettings;
use mto_core::storage::SyncWait;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// 機器を見直す間隔。Windows から機器の抜き差しの知らせを受けられないとき（とテストのとき）。
const TICK: Duration = Duration::from_secs(3);
/// 知らせを受けられるときの見直しの間隔（念のための見回り）。
const TICK_IDLE: Duration = Duration::from_secs(15);
/// 抜き差しの知らせのあと、続けて見直す回数と間隔（つないだ直後のドライブは、すぐには中を読めないため）。
const BURST: u32 = 8;
const TICK_BURST: Duration = Duration::from_secs(1);
static BURST_LEFT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// 同期の様子（画面の `SyncState` と同じ形）。
#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncView {
    device_key: String,
    device_name: String,
    albums: Vec<SyncAlbumRow>,
    total_tracks: usize,
    total_bytes: u64,
    index: usize,
    finished: usize,
    bytes_done: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pending_bytes: Option<u64>,
    cur_bytes: u64,
    done_by_album: BTreeMap<String, usize>,
    current_album: Option<String>,
    current_title: Option<String>,
    encoding: Option<String>,
    outcome: Option<OutcomeView>,
    error: Option<String>,
    ended_at: Option<f64>,
    ok_count: usize,
    canceling: bool,
    carried_ok: usize,
    carried_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    started_at: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    started_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wait: Option<SyncWait>,
}

impl SyncView {
    fn running(&self) -> bool {
        self.outcome.is_none() && self.error.is_none()
    }
}

/// 画面に知らせること（`bg`）。
#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UiEvent {
    /// 機器の一覧が変わった（見直すたびに送る）。
    Devices { devices: Vec<DeviceView> },
    /// つないだ機器の欄を出す。`preview` なら同期の内容も出す。
    Show { key: String, preview: bool },
    /// 登録していない機器をつないだ。登録の画面を出す。
    NewDevice { device: DeviceView },
    /// Windows の通知を押した（同期や登録しないは、ここで済ませる。それ以外を画面に渡す）。
    Toast { tag: String, action: String },
    /// 同期の始まり・終わりと、同期待ちの列。
    Sync {
        sync: Option<SyncView>,
        queue: Vec<String>,
    },
}

#[derive(Default)]
struct Bg {
    sync: Option<SyncView>,
    /// 同期待ちの機器（2 台目から）。
    queue: Vec<String>,
    /// 前に見たとき、つながっていた登録済みの機器。最初は None（起動したときつながっている機器にも応える）。
    before: Option<HashSet<String>>,
    /// 登録の画面を出した、登録していない機器（`stable_id`）。
    prompted: HashSet<String>,
    devices: Vec<DeviceView>,
    /// ウィンドウを作り直しているあいだに起きたこと。画面が `bg_state` で受け取る。
    pending: Vec<UiEvent>,
    /// 画面が受け持っている作業がある（CD の取り込み）。閉じても画面を捨てずに隠す。
    ui_busy: bool,
}

static BG: LazyLock<Mutex<Bg>> = LazyLock::new(Default::default);
static POKE: LazyLock<(Mutex<bool>, Condvar)> = LazyLock::new(Default::default);

pub fn key_of(d: &DeviceView) -> String {
    d.id.clone()
        .or_else(|| d.info.as_ref().map(|i| i.target.clone()))
        .unwrap_or_default()
}

fn name_of(d: &DeviceView) -> String {
    d.settings
        .as_ref()
        .map(|s| s.name.clone())
        .or_else(|| d.info.as_ref().map(|i| i.device_name.clone()))
        .unwrap_or_default()
}

fn now_secs_f64() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// 曲数などの数（3 けたごとにカンマ）。画面の `count` と同じ。
fn count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 容量（1024 を単位に、有効数字 3 けた）。画面の `bytesText` と同じ。
fn bytes_text(b: u64) -> String {
    const UNITS: [(&str, f64); 4] = [
        ("TB", 1024f64 * 1024.0 * 1024.0 * 1024.0),
        ("GB", 1024f64 * 1024.0 * 1024.0),
        ("MB", 1024f64 * 1024.0),
        ("KB", 1024f64),
    ];
    let v = b as f64;
    for (u, n) in UNITS {
        if v >= n {
            let x = v / n;
            let t = if x >= 100.0 {
                count(x.round() as usize)
            } else if x >= 10.0 {
                format!("{x:.1}")
            } else {
                format!("{x:.2}")
            };
            return format!("{t} {u}");
        }
    }
    if b == 0 { "0 GB".into() } else { "1 KB".into() }
}

// ---- 画面とウィンドウ ----

/// 画面に知らせる。ウィンドウがなければ、作り直した画面に渡すために取っておく。
fn ui(app: &AppHandle, e: UiEvent) {
    if app.get_webview_window("main").is_some() {
        let _ = app.emit("bg", e);
    } else if !matches!(e, UiEvent::Devices { .. } | UiEvent::Sync { .. }) {
        BG.lock().unwrap().pending.push(e);
    }
}

fn emit_sync(app: &AppHandle) {
    let (sync, queue) = {
        let bg = BG.lock().unwrap();
        (bg.sync.clone(), bg.queue.clone())
    };
    tray_status(app, sync.as_ref());
    let _ = app.emit("bg", UiEvent::Sync { sync, queue });
}

/// ウィンドウを前に出す。なければ作る（作ったら true）。
pub fn show_window(app: &AppHandle) -> bool {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return false;
    }
    create_window(app);
    true
}

/// ウィンドウを作る（tauri.conf.json の設定で）。
pub fn create_window(app: &AppHandle) {
    let Some(cfg) = app.config().app.windows.first().cloned() else {
        return;
    };
    let w = match tauri::WebviewWindowBuilder::from_config(app, &cfg).and_then(|b| b.build()) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("ウィンドウを作れません: {e}");
            return;
        }
    };
    // 前に閉じたときの位置と大きさに戻す（このアプリが動いているあいだだけ覚えておく）。
    match *PLACE.lock().unwrap() {
        Some(p) => {
            let _ = w.set_size(p.size);
            let _ = w.set_position(p.pos);
            if p.maximized {
                let _ = w.maximize();
            }
        }
        None => crate::fit_to_screen(&w),
    }
    // テストのときは、使っている人の画面のじゃまにならないよう画面の外に置く（描画は止めない）。
    // MTO_TEST_SHOW=1 なら、ふつうに出す。
    if mto_device::targets::test_root().is_some() && std::env::var_os("MTO_TEST_SHOW").is_none() {
        let _ = w.set_position(tauri::PhysicalPosition::new(-32000, -32000));
        let _ = w.set_skip_taskbar(true);
    }
    let _ = w.show();
    let _ = w.set_focus();
}

#[derive(Clone, Copy)]
struct Place {
    pos: tauri::PhysicalPosition<i32>,
    size: tauri::PhysicalSize<u32>,
    maximized: bool,
}
static PLACE: Mutex<Option<Place>> = Mutex::new(None);

/// アプリが前に出ていないときだけ、Windows の通知を出す。
pub fn notify(app: &AppHandle, tag: &str, title: &str, body: &str, buttons: &[(&str, String)]) {
    let front = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
    if front {
        return;
    }
    let buttons: Vec<toast::ToastButton> = buttons
        .iter()
        .map(|(id, label)| toast::ToastButton {
            id: (*id).to_string(),
            label: label.clone(),
        })
        .collect();
    if let Err(e) = toast::show(app, tag, title, body, &buttons) {
        eprintln!("通知を出せません: {e}");
    }
}

/// 画面が受け持っている作業（CD の取り込み）があるか。閉じたときに画面を捨てるかを決める。
pub fn set_ui_busy(busy: bool) {
    BG.lock().unwrap().ui_busy = busy;
}

/// ウィンドウを閉じようとした。通知領域に残すなら、画面を捨てて（取り込み中は隠して）動き続ける。
pub fn on_close_requested(app: &AppHandle, window: &tauri::Window, api: &tauri::CloseRequestApi) {
    // 閉じたら音楽も止める（一時停止。開き直して「再生」で続きから）。最小化では止めない。
    crate::player::pause(&app.state::<crate::player::PlayerState>());
    crate::player::save_now(&app.state::<crate::player::PlayerState>());
    let settings = app.state::<AppState>().snapshot();
    if !stays_in_tray(&settings.background) {
        return;
    }
    // 最小化しているときは位置を覚えない（画面の外の値になる）。
    if !window.is_minimized().unwrap_or(false) {
        let maximized = window.is_maximized().unwrap_or(false);
        if let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) {
            let mut place = PLACE.lock().unwrap();
            // 最大化しているときは、元に戻したときの位置と大きさを残しておく。
            *place = match (maximized, *place) {
                (true, Some(prev)) => Some(Place { maximized, ..prev }),
                _ => Some(Place {
                    pos,
                    size,
                    maximized,
                }),
            };
        }
    }
    if BG.lock().unwrap().ui_busy {
        api.prevent_close();
        let _ = window.hide();
    }
    if !settings.background.tray_hint_shown {
        let _ = app
            .state::<AppState>()
            .update(|s| s.background.tray_hint_shown = true);
        let _ = toast::show(
            app,
            "tray",
            &mto_core::msg!(
                "Music Take-Out は通知領域で動作しています",
                "Music Take-Out is still running in the notification area"
            ),
            &mto_core::msg!(
                "機器を接続すると同期を開始します。終了は通知領域のアイコンから行えます",
                "It syncs when you connect a device. Quit from the notification area icon"
            ),
            &[],
        );
    }
}

/// 閉じても通知領域に残るか（テストのときも残る。アイコンは出さない）。
pub fn stays_in_tray(b: &BackgroundSettings) -> bool {
    b.close_to_tray
}

/// 終了する。同期中なら中断して、書き終えるのを少し待つ。
pub fn quit(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        if state.syncing.load(Ordering::SeqCst) {
            state.cancel.store(true, Ordering::SeqCst);
            for _ in 0..100 {
                if !state.syncing.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        // CD の取り込み中なら止める（書きかけのファイルを残さない）。
        crate::cd::stop_ripping(&app.state::<crate::cd::CdState>());
        // 音を絞り終えてから終わる。
        crate::player::pause(&app.state::<crate::player::PlayerState>());
        std::thread::sleep(Duration::from_millis(120));
        crate::player::save_now(&app.state::<crate::player::PlayerState>());
        QUITTING.store(true, Ordering::SeqCst);
        app.exit(0);
    });
}

/// 「終了」を選んだ（ウィンドウがなくなっても終わらずにいるのをやめる）。
pub static QUITTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// ---- 通知領域のアイコン ----

const TRAY: &str = "main";

pub fn start_tray(app: &AppHandle) {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    if mto_device::targets::test_root().is_some() || app.tray_by_id(TRAY).is_some() {
        return;
    }
    *TRAY_PCT.lock().unwrap() = None;
    let build = || -> tauri::Result<()> {
        let open = MenuItem::with_id(
            app,
            "open",
            mto_core::msg!("開く", "Open"),
            true,
            None::<&str>,
        )?;
        let quit_item = MenuItem::with_id(
            app,
            "quit",
            mto_core::msg!("終了", "Quit"),
            true,
            None::<&str>,
        )?;
        let menu = Menu::with_items(app, &[&open, &quit_item])?;
        let mut b = TrayIconBuilder::with_id(TRAY)
            .tooltip("Music Take-Out")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, e| match e.id.as_ref() {
                "open" => {
                    show_window(app);
                }
                "quit" => quit(app),
                _ => {}
            })
            .on_tray_icon_event(|tray, e| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = e
                {
                    show_window(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            b = b.icon(icon.clone());
        }
        b.build(app)?;
        Ok(())
    };
    if let Err(e) = build() {
        eprintln!("通知領域のアイコンを出せません: {e}");
    }
}

pub fn stop_tray(app: &AppHandle) {
    let _ = app.remove_tray_by_id(TRAY);
}

/// アイコンにマウスを載せたときの文。同期中なら機器の名前と進み具合。
fn tray_status(app: &AppHandle, sync: Option<&SyncView>) {
    let Some(tray) = app.tray_by_id(TRAY) else {
        return;
    };
    tray_progress(app, sync.filter(|s| s.running()).map(pct));
    let text = match sync.filter(|s| s.running()) {
        Some(s) => format!(
            "Music Take-Out · {}",
            mto_core::msg!("{} と同期中", "Syncing with {}", s.device_name)
        ),
        None => "Music Take-Out".to_string(),
    };
    let _ = tray.set_tooltip(Some(text));
}

/// 進んだ割合（0〜100）。画面の syncPct と同じ数え方（量で数え、量が分からなければ曲数）。
fn pct(s: &SyncView) -> u32 {
    let ratio = if s.total_bytes > 0 {
        let done = s.bytes_done + s.cur_bytes.min(s.pending_bytes.unwrap_or(0));
        (done as f64 / s.total_bytes as f64).min(1.0)
    } else if s.total_tracks > 0 {
        s.finished as f64 / s.total_tracks as f64
    } else {
        0.0
    };
    (ratio * 100.0).floor() as u32
}

/// アイコンに出している割合（None ならふだんのアイコン）。
static TRAY_PCT: Mutex<Option<u32>> = Mutex::new(None);

/// 同期中は、アイコンの下に進み具合の帯を描く（画面の進み具合と同じ色）。割合が変わったときだけ描き直す。
fn tray_progress(app: &AppHandle, p: Option<u32>) {
    {
        let mut last = TRAY_PCT.lock().unwrap();
        if *last == p {
            return;
        }
        *last = p;
    }
    let (Some(tray), Some(base)) = (app.tray_by_id(TRAY), app.default_window_icon()) else {
        return;
    };
    let icon = match p {
        None => base.clone().to_owned(),
        Some(p) => progress_icon(base, p),
    };
    let _ = tray.set_icon(Some(icon));
}

fn progress_icon(base: &tauri::image::Image<'_>, p: u32) -> tauri::image::Image<'static> {
    // 画面の --holo と同じ色の並び。
    const HOLO: [(f32, [u8; 3]); 7] = [
        (0.0, [0xe9, 0xee, 0xf3]),
        (0.17, [0x7f, 0xd4, 0xf5]),
        (0.34, [0xa7, 0x9b, 0xf3]),
        (0.5, [0xf3, 0x9b, 0xcb]),
        (0.66, [0xa7, 0x9b, 0xf3]),
        (0.83, [0x7f, 0xd4, 0xf5]),
        (1.0, [0xe9, 0xee, 0xf3]),
    ];
    let holo = |x: f32| -> [u8; 3] {
        let i = HOLO
            .iter()
            .rposition(|(at, _)| *at <= x)
            .unwrap_or(0)
            .min(HOLO.len() - 2);
        let (a, ca) = HOLO[i];
        let (b, cb) = HOLO[i + 1];
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        std::array::from_fn(|k| (ca[k] as f32 + (cb[k] as f32 - ca[k] as f32) * t).round() as u8)
    };
    let (w, h) = (base.width() as usize, base.height() as usize);
    let mut px = base.rgba().to_vec();
    // 下の 1/4 を帯にする（小さく縮めても見える太さ）。
    let top = h - (h / 4).max(2);
    let filled = (w as u32 * p / 100) as usize;
    for y in top..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let c = if x < filled {
                let [r, g, b] = holo(x as f32 / w as f32);
                [r, g, b, 255]
            } else {
                [0x0b, 0x0b, 0x0d, 235]
            };
            px[i..i + 4].copy_from_slice(&c);
        }
    }
    tauri::image::Image::new_owned(px, w as u32, h as u32)
}

// ---- Windows の起動のとき ----

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_NAME: &str = "Music Take-Out";

/// 「Windows の起動時に開く」を Windows に知らせる（オンなら今の場所で書き直す。アプリを更新して場所が変わっても合う）。
pub fn apply_autostart(on: bool) {
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    use windows::core::HSTRING;
    if mto_device::targets::test_root().is_some() {
        return;
    }
    let key = HSTRING::from(RUN_KEY);
    let name = HSTRING::from(RUN_NAME);
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else {
                return;
            };
            let value: Vec<u16> = format!("\"{}\" --background", exe.display())
                .encode_utf16()
                .chain([0])
                .collect();
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &key,
                &name,
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                (value.len() * 2) as u32,
            );
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name);
        }
    }
}

/// ウィンドウを出さずに起動するか（Windows の起動のときに付ける引数）。
pub fn started_in_background() -> bool {
    std::env::args().any(|a| a == "--background")
}

// ---- 機器の見張り ----

/// 見張りを始める（起動したときに一度）。
pub fn start(app: AppHandle) {
    let listening = mto_device::targets::test_root().is_none() && listen_device_changes();
    std::thread::spawn(move || {
        loop {
            tick(&app);
            // 1 台をつなぐと知らせがいくつも続けて来るので、少し間を置いてまとめて見る。
            if listening {
                std::thread::sleep(Duration::from_millis(300));
            }
            let wait = if !listening {
                TICK
            } else if BURST_LEFT
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok()
            {
                TICK_BURST
            } else {
                TICK_IDLE
            };
            let (m, c) = &*POKE;
            let g = m.lock().unwrap();
            let (mut g, _) = c.wait_timeout_while(g, wait, |p| !*p).unwrap();
            *g = false;
        }
    });
}

/// Windows から、機器の抜き差しの知らせを受ける（USB の機器・ドライブ・MTP の機器など、すべての種類）。
fn listen_device_changes() -> bool {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_NOTIFY_ACTION, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
        CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        CM_Register_Notification, CR_SUCCESS, HCMNOTIFICATION,
    };
    unsafe extern "system" fn changed(
        _: HCMNOTIFICATION,
        _: *const core::ffi::c_void,
        _: CM_NOTIFY_ACTION,
        _: *const CM_NOTIFY_EVENT_DATA,
        _: u32,
    ) -> u32 {
        BURST_LEFT.store(BURST, Ordering::SeqCst);
        poke();
        0
    }
    let filter = CM_NOTIFY_FILTER {
        cbSize: std::mem::size_of::<CM_NOTIFY_FILTER>() as u32,
        Flags: CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        ..Default::default()
    };
    let mut handle = HCMNOTIFICATION::default();
    // 受け付けの印は、アプリが終わるまで持ち続ける（解除しない）。
    let r = unsafe { CM_Register_Notification(&filter, None, Some(changed), &mut handle) };
    if r != CR_SUCCESS {
        eprintln!(
            "機器の抜き差しの知らせを受けられません（{}）。数秒ごとに見直します",
            r.0
        );
        return false;
    }
    true
}

/// すぐに見直す（MTO Link のつながりが変わった、同期が終わった、など）。
pub fn poke() {
    let (m, c) = &*POKE;
    *m.lock().unwrap() = true;
    c.notify_all();
}

/// `list_devices` が読んだ一覧で、新しくつながった機器に応える（見張りからも、画面から読み直したときも）。
/// 新しくつながった登録済みの機器は「接続したとき」の設定で、登録していない機器は登録の画面と通知で。
pub fn observe(app: &AppHandle, ds: &[DeviceView]) {
    let now: HashSet<String> = ds
        .iter()
        .filter(|d| d.connected && d.id.is_some() && d.settings.is_some())
        .map(key_of)
        .collect();
    let (newly, fresh) = {
        let mut bg = BG.lock().unwrap();
        bg.devices = ds.to_vec();
        let before = bg.before.replace(now.clone());
        let newly: Vec<DeviceView> = ds
            .iter()
            .filter(|d| {
                now.contains(&key_of(d)) && !before.as_ref().is_some_and(|b| b.contains(&key_of(d)))
            })
            .cloned()
            .collect();
        // 同期待ちに並んだまま外れた機器は、列から外す。
        bg.queue.retain(|k| now.contains(k));
        // 外した機器は、次につないだときにまた登録を案内する（登録を解除してからつなぎ直したときなど）。
        bg.prompted.retain(|id| {
            ds.iter()
                .any(|d| d.connected && d.info.as_ref().is_some_and(|i| &i.stable_id == id))
        });
        let fresh = ds
            .iter()
            .find(|d| {
                d.connected
                    && d.settings.is_none()
                    && d.info
                        .as_ref()
                        .is_some_and(|i| !bg.prompted.contains(&i.stable_id))
            })
            .cloned();
        if let Some(i) = fresh.as_ref().and_then(|d| d.info.as_ref()) {
            bg.prompted.insert(i.stable_id.clone());
        }
        (newly, fresh)
    };
    let _ = app.emit(
        "bg",
        UiEvent::Devices {
            devices: ds.to_vec(),
        },
    );
    if let Some(d) = fresh
        && let Some(info) = &d.info
    {
        ui(app, UiEvent::NewDevice { device: d.clone() });
        if app.state::<AppState>().snapshot().notify.connect {
            notify(
                app,
                &format!("new:{}", info.stable_id),
                &mto_core::msg!("新しい機器 · {}", "New device · {}", name_of(&d)),
                "",
                &[
                    ("register", mto_core::msg!("登録…", "Set up…")),
                    ("ignore", mto_core::msg!("登録しない", "Don’t set up")),
                ],
            );
        }
    }
    if !newly.is_empty() {
        // 同期の内容を数えるのに時間がかかるので、別のスレッドで（呼んだ側を待たせない）。
        let app = app.clone();
        std::thread::spawn(move || {
            for d in newly {
                on_connected(&app, d);
            }
        });
    }
}

fn tick(app: &AppHandle) {
    // テストのときは、通知領域のアイコンの代わりに、設定の隣の `test-open` でウィンドウを開き直す（tools/e2e の reopen）。
    if mto_device::targets::test_root().is_some() {
        let f = mto_core::settings::Settings::default_path().with_file_name("test-open");
        if std::fs::remove_file(&f).is_ok() {
            let app2 = app.clone();
            let _ = app.run_on_main_thread(move || {
                show_window(&app2);
            });
        }
    }
    let state = app.state::<AppState>();
    // 同期中は機器を読みに行かない（転送のじゃまをしない）。終わったら見直す。
    if state.syncing.load(Ordering::SeqCst) {
        return;
    }
    if let Err(e) = tauri::async_runtime::block_on(crate::list_devices(app.clone(), state.clone()))
    {
        eprintln!("機器を読めません: {e}");
    }
}

/// 登録済みの機器がつながった。その機器の「接続したとき」の設定で応える。
fn on_connected(app: &AppHandle, d: DeviceView) {
    let state = app.state::<AppState>();
    let (Some(id), Some(info), Some(dev)) = (d.id.clone(), d.info.clone(), d.settings.clone())
    else {
        return;
    };
    // MTO Link のスマホは、スマホの画面で数えてから同期する（「今回は同期しない」もスマホで選べる）。
    use mto_core::settings::OnConnect;
    let aoa = info.transport == "aoa";
    let mode = if aoa && dev.on_connect != OnConnect::Nothing {
        OnConnect::Auto
    } else {
        dev.on_connect
    };
    if mode == OnConnect::Nothing {
        return;
    }
    let key = key_of(&d);
    // 同期の途中で外れてつなぎ直したときは、同期の画面が続きを受け持つ。
    // 終わった同期の結果が残っているだけなら、それを閉じて今の様子を出す。
    {
        let mut bg = BG.lock().unwrap();
        if let Some(s) = &bg.sync
            && s.device_key == key
        {
            if s.running() {
                return;
            }
            if s.outcome.as_ref().is_some_and(|o| o.disconnected) {
                // 「自動で同期」の機器は、つなぎ直したら続きから同期する（ウィンドウを閉じていても）。
                // そうでなければ、機器の欄の「続ける」を待つ。
                if mode == OnConnect::Auto {
                    drop(bg);
                    run_sync(app, key, false, true, false);
                }
                return;
            }
            bg.sync = None;
            drop(bg);
            emit_sync(app);
        }
    }
    let st = match tauri::async_runtime::block_on(crate::device_status(
        state.clone(),
        info.target.clone(),
        id,
        info.total_bytes,
        info.free_bytes,
    )) {
        Ok(st) => st,
        Err(_) => {
            // ライブラリがまだないときなど。理由は機器の欄で知らせる。
            ui(
                app,
                UiEvent::Show {
                    key,
                    preview: false,
                },
            );
            return;
        }
    };
    // 同期するものがなくても、つないだ機器の欄は出す（通知は出さない）。
    if st.next_tracks == 0 && st.remove_tracks == 0 && st.playlists_pending == 0 {
        ui(
            app,
            UiEvent::Show {
                key,
                preview: false,
            },
        );
        return;
    }
    let name = name_of(&d);
    let free_after = st.free_bytes as i128 - st.next_bytes as i128 + st.remove_bytes as i128;
    let notify_on = state.snapshot().notify.connect;
    let tag = format!("dev:{key}");
    let open = ("open", mto_core::msg!("開く", "Open"));
    if free_after < 0 || st.limit_over > 0 {
        ui(
            app,
            UiEvent::Show {
                key,
                preview: false,
            },
        );
        if notify_on {
            notify(
                app,
                &tag,
                &mto_core::msg!("{} と同期できませんでした", "Couldn’t sync with {}", name),
                &if free_after < 0 {
                    mto_core::msg!("機器の空き容量が足りません", "Not enough space on device")
                } else {
                    mto_core::msg!("音楽の上限を超えます", "Over the music limit")
                },
                &[open],
            );
        }
        return;
    }
    let plus = mto_core::msg!(
        "+{}曲 · {}",
        "+{} songs · {}",
        count(st.next_tracks),
        bytes_text(st.next_bytes)
    );
    if mode == OnConnect::Auto && st.ffmpeg_missing.is_none() {
        let busy = BG
            .lock()
            .unwrap()
            .sync
            .as_ref()
            .is_some_and(|s| s.running());
        if !busy {
            ui(
                app,
                UiEvent::Show {
                    key: key.clone(),
                    preview: false,
                },
            );
            notify(
                app,
                &tag,
                &mto_core::msg!("{} と同期中", "Syncing with {}", name),
                if st.next_tracks > 0 { &plus } else { "" },
                &[],
            );
        }
        // ほかの機器を同期しているあいだは、同期待ちに並べる。
        run_sync(app, key, false, false, false);
        return;
    }
    // 「同期の内容を表示」：右半分に同期の内容を出す。
    ui(app, UiEvent::Show { key, preview: true });
    if notify_on {
        notify(
            app,
            &tag,
            &name,
            &plus,
            &[("sync", mto_core::msg!("同期", "Sync")), open],
        );
    }
}

// ---- 同期 ----

/// 機器の同期を始める。ほかの機器を同期しているあいだは、同期待ちに並べる。
/// `resume` は中断や切断のあとの続き（送った分を引き継いで数える）。`now` は MTO Link で待たずに始める。
pub fn run_sync(app: &AppHandle, key: String, skip_encode: bool, resume: bool, now: bool) {
    let (target, id) = {
        let mut bg = BG.lock().unwrap();
        let Some(d) = bg
            .devices
            .iter()
            .find(|d| key_of(d) == key && d.connected)
            .cloned()
        else {
            return;
        };
        let (Some(id), Some(info)) = (d.id.clone(), d.info.clone()) else {
            return;
        };
        if let Some(s) = &bg.sync
            && s.running()
        {
            if s.device_key != key && !bg.queue.contains(&key) {
                bg.queue.push(key);
                drop(bg);
                emit_sync(app);
            }
            return;
        }
        let carry = bg.sync.take().filter(|s| resume && s.device_key == key);
        let carried_ok = carry.as_ref().map(|c| c.ok_count).unwrap_or(0);
        let carried_bytes = carry.as_ref().map(|c| c.bytes_done).unwrap_or(0);
        bg.sync = Some(SyncView {
            device_key: key.clone(),
            device_name: name_of(&d),
            total_tracks: carry.as_ref().map(|c| c.total_tracks).unwrap_or(0),
            total_bytes: carry.as_ref().map(|c| c.total_bytes).unwrap_or(0),
            finished: carried_ok,
            ok_count: carried_ok,
            bytes_done: carried_bytes,
            carried_ok,
            carried_bytes,
            ..Default::default()
        });
        bg.queue.retain(|k| *k != key);
        (info.target, id)
    };
    emit_sync(app);
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let r = tauri::async_runtime::block_on(crate::start_sync(
            app.clone(),
            state,
            target,
            id,
            Some(skip_encode),
            Some(now),
        ));
        finish(&app, r);
    });
}

/// 同期の知らせを、集めてから画面に送る（`start_sync` から呼ぶ）。
pub fn sync_event(app: &AppHandle, e: SyncEvent) {
    let p = {
        let mut bg = BG.lock().unwrap();
        bg.sync.as_mut().map(|s| {
            apply(s, &e);
            pct(s)
        })
    };
    if p.is_some() {
        tray_progress(app, p);
    }
    let _ = app.emit("sync", e);
}

/// 画面の SyncView.tsx と同じ数え方。
fn apply(s: &mut SyncView, e: &SyncEvent) {
    match e {
        SyncEvent::Waiting { wait } => s.wait = Some(*wait),
        SyncEvent::Started {
            albums,
            total_tracks,
            total_bytes,
        } => {
            s.wait = None;
            s.albums = albums.clone();
            s.total_tracks = total_tracks + s.carried_ok;
            s.total_bytes = total_bytes + s.carried_bytes;
            s.started_at = Some(now_secs_f64() * 1000.0);
            s.started_bytes = Some(s.bytes_done);
        }
        SyncEvent::Track {
            index,
            album,
            title,
            bytes,
            ..
        } => {
            s.index = *index;
            s.current_album = Some(album.clone());
            s.current_title = Some(title.clone());
            s.encoding = None;
            s.pending_bytes = Some(*bytes);
            s.cur_bytes = 0;
        }
        SyncEvent::Bytes { done } => s.cur_bytes = *done,
        SyncEvent::Encoding { tag } => s.encoding = Some(tag.clone()),
        SyncEvent::Finished { album, ok, .. } => {
            s.finished += 1;
            s.cur_bytes = 0;
            if *ok {
                s.ok_count += 1;
                s.bytes_done += s.pending_bytes.unwrap_or(0);
            }
            *s.done_by_album.entry(album.clone()).or_default() += 1;
        }
    }
}

/// 同期が終わった：結果を残し、通知を出し、同期待ちの次の機器を始める。
fn finish(app: &AppHandle, r: Result<OutcomeView, String>) {
    let done = {
        let mut bg = BG.lock().unwrap();
        let Some(s) = bg.sync.as_mut() else {
            return;
        };
        match r {
            Ok(o) => s.outcome = Some(o),
            Err(e) => s.error = Some(e),
        }
        s.ended_at = Some(now_secs_f64());
        s.canceling = false;
        s.clone()
    };
    emit_sync(app);
    notify_end(app, &done);
    poke();
    // 同期待ちの次の機器（外れた機器は飛ばす）。
    loop {
        let next = {
            let mut bg = BG.lock().unwrap();
            if bg.queue.is_empty() {
                None
            } else {
                Some(bg.queue.remove(0))
            }
        };
        let Some(next) = next else { break };
        let connected = BG
            .lock()
            .unwrap()
            .devices
            .iter()
            .any(|d| key_of(d) == next && d.connected);
        if connected {
            run_sync(app, next, false, false, false);
            break;
        }
    }
    emit_sync(app);
}

/// 同期が終わったことを、Windows の通知でも知らせる（アプリが前に出ていなければ）。
fn notify_end(app: &AppHandle, s: &SyncView) {
    let tag = format!("dev:{}", s.device_key);
    let o = s.outcome.as_ref();
    if o.is_some_and(|o| o.cancelled || o.skipped) {
        toast::hide(&tag);
        return;
    }
    let open = ("open", mto_core::msg!("開く", "Open"));
    let failed = o.map(|o| o.failed.len()).unwrap_or(0);
    if s.error.is_some() || o.is_some_and(|o| o.disconnected) || failed > 0 {
        let why = match (&s.error, o) {
            (Some(e), _) => e.clone(),
            (None, Some(o)) if o.disconnected => mto_core::msg!("接続が切れました", "Disconnected"),
            _ => mto_core::msg!(
                "{}曲を転送できませんでした",
                "Couldn’t send {} songs",
                failed
            ),
        };
        notify(
            app,
            &tag,
            &mto_core::msg!(
                "{} と同期できませんでした",
                "Couldn’t sync with {}",
                s.device_name
            ),
            &why,
            &[open],
        );
    } else if app.state::<AppState>().snapshot().notify.sync_done {
        // 曲を送らなかった同期（プレイリストだけ・削除だけ）は「0曲を追加」と出さない。
        let body = if s.ok_count > 0 {
            mto_core::msg!("{}曲を追加しました", "{} songs added", count(s.ok_count))
        } else {
            String::new()
        };
        // USB ストレージなら、通知から取り外せるようにする（MTP の機器はそのまま抜いてよい）。
        let drive = BG
            .lock()
            .unwrap()
            .devices
            .iter()
            .find(|d| key_of(d) == s.device_key)
            .and_then(|d| d.info.as_ref())
            .is_some_and(|i| i.transport == "drive");
        let eject = ("eject", mto_core::msg!("取り外す", "Eject"));
        notify(
            app,
            &tag,
            &mto_core::msg!("同期完了 · {}", "Sync complete · {}", s.device_name),
            &body,
            if drive {
                std::slice::from_ref(&eject)
            } else {
                &[]
            },
        );
    }
}

/// 中止を押した（転送中の曲を書き終えるまで待つ）。
pub fn mark_canceling() {
    if let Some(s) = BG.lock().unwrap().sync.as_mut()
        && s.running()
    {
        s.canceling = true;
    }
}

/// MTO Link：スマホで「今回は同期しない」のあとに「今すぐ同期」が押された。
pub fn aoa_go(app: &AppHandle, target: &str) {
    let key = BG
        .lock()
        .unwrap()
        .devices
        .iter()
        .find(|d| {
            d.connected
                && d.settings.is_some()
                && d.info.as_ref().is_some_and(|i| i.target == target)
        })
        .map(key_of);
    if let Some(key) = key {
        ui(
            app,
            UiEvent::Show {
                key: key.clone(),
                preview: false,
            },
        );
        run_sync(app, key, false, false, true);
    }
}

/// Windows の通知を押した。同期と「登録しない」はウィンドウを開かずに済ませる。
pub fn on_toast(app: &AppHandle, tag: String, action: String) {
    if let Some(key) = tag.strip_prefix("dev:")
        && action == "sync"
    {
        ui(
            app,
            UiEvent::Show {
                key: key.to_string(),
                preview: false,
            },
        );
        run_sync(app, key.to_string(), false, false, true);
        return;
    }
    if let Some(key) = tag.strip_prefix("dev:")
        && action == "eject"
    {
        let d = BG
            .lock()
            .unwrap()
            .devices
            .iter()
            .find(|d| key_of(d) == key)
            .cloned();
        if let Some(d) = d {
            let app = app.clone();
            std::thread::spawn(move || {
                let name = name_of(&d);
                let tag = format!("dev:{}", key_of(&d));
                match eject(&app, &d) {
                    Ok(()) => notify(
                        &app,
                        &tag,
                        &mto_core::msg!(
                            "{} を安全に取り外せます",
                            "{} can be safely removed",
                            name
                        ),
                        "",
                        &[],
                    ),
                    Err(e) => notify(
                        &app,
                        &tag,
                        &mto_core::msg!("{} を取り外せませんでした", "Couldn’t eject {}", name),
                        &e,
                        &[],
                    ),
                }
            });
        }
        return;
    }
    if let Some(stable) = tag.strip_prefix("new:")
        && action == "ignore"
    {
        let name = BG
            .lock()
            .unwrap()
            .devices
            .iter()
            .find(|d| d.info.as_ref().is_some_and(|i| i.stable_id == stable))
            .map(name_of);
        let state = app.state::<AppState>();
        let _ = state.update(|s| {
            if let Some(n) = name.filter(|n| !n.is_empty()) {
                s.ignored_names.insert(stable.to_string(), n);
            }
            if !s.ignored.iter().any(|i| i == stable) {
                s.ignored.push(stable.to_string());
            }
        });
        poke();
        return;
    }
    let created = show_window(app);
    let e = UiEvent::Toast { tag, action };
    if created {
        BG.lock().unwrap().pending.push(e);
    } else {
        let _ = app.emit("bg", e);
    }
}

/// 機器を取り外す（USB ストレージだけ）。同期中は断る。
/// 試験（tools/e2e）の機器は、抜いたときと同じに、フォルダーの名前の頭に `_` を付ける。
pub fn eject(app: &AppHandle, d: &DeviceView) -> Result<(), String> {
    if app.state::<AppState>().syncing.load(Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "同期の完了後に取り外してください",
            "Wait for the sync to finish"
        ));
    }
    let target = d
        .info
        .as_ref()
        .map(|i| i.target.clone())
        .unwrap_or_default();
    let r = if let Some(folder) = target.strip_prefix("test:") {
        let p = std::path::Path::new(folder);
        let off = p.with_file_name(format!(
            "_{}",
            p.file_name().unwrap_or_default().to_string_lossy()
        ));
        let _ = std::fs::remove_dir_all(&off);
        std::fs::rename(p, off).map_err(|e| e.to_string())
    } else if let Some(letter) = target.strip_prefix("drive:") {
        mto_device::eject::eject_drive(letter).map_err(|e| e.to_string())
    } else {
        Err(mto_core::msg!(
            "この機器は、操作をせずにそのまま取り外せます",
            "You can unplug this device as is"
        ))
    };
    poke();
    r
}

/// 画面の「取り外す」。
#[tauri::command]
pub async fn eject_device(app: AppHandle, key: String) -> Result<(), String> {
    let d = BG
        .lock()
        .unwrap()
        .devices
        .iter()
        .find(|d| key_of(d) == key)
        .cloned();
    let Some(d) = d else {
        return Err(mto_core::msg!("機器が見つかりません", "Device not found"));
    };
    tauri::async_runtime::spawn_blocking(move || eject(&app, &d))
        .await
        .map_err(|e| e.to_string())?
}

// ---- 画面から ----

#[derive(Serialize)]
pub struct BgState {
    sync: Option<SyncView>,
    queue: Vec<String>,
    /// ウィンドウがないあいだに起きたこと（開いたときに一度だけ渡す）。
    pending: Vec<UiEvent>,
}

/// 今の様子（画面を作ったときに読む）。
#[tauri::command]
pub fn bg_state() -> BgState {
    let mut bg = BG.lock().unwrap();
    BgState {
        sync: bg.sync.clone(),
        queue: bg.queue.clone(),
        pending: std::mem::take(&mut bg.pending),
    }
}

/// 同期を始める（画面の「同期」ボタンなど）。
#[tauri::command]
pub fn bg_sync(app: AppHandle, key: String, skip_encode: bool, resume: bool, now: bool) {
    run_sync(&app, key, skip_encode, resume, now);
}

/// 終わった同期の結果を閉じる。
#[tauri::command]
pub fn bg_close_sync(app: AppHandle) {
    {
        let mut bg = BG.lock().unwrap();
        if bg.sync.as_ref().is_some_and(|s| !s.running()) {
            bg.sync = None;
        }
    }
    emit_sync(&app);
    poke();
}

/// 同期待ちの列から外す。
#[tauri::command]
pub fn bg_unqueue(app: AppHandle, key: String) {
    BG.lock().unwrap().queue.retain(|k| *k != key);
    emit_sync(&app);
}

/// 画面が CD を取り込んでいるか（閉じても画面を捨てずに隠すため）。
#[tauri::command]
pub fn bg_ui_busy(busy: bool) {
    set_ui_busy(busy);
}

/// 「閉じたら通知領域に残す」「Windows の起動時に開く」。
#[tauri::command]
pub fn set_background(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    background: BackgroundSettings,
) -> crate::Res<mto_core::settings::Settings> {
    let s = state.update(|s| {
        let shown = s.background.tray_hint_shown;
        s.background = background;
        s.background.tray_hint_shown = shown;
    })?;
    apply_autostart(s.background.start_at_login);
    if stays_in_tray(&s.background) {
        start_tray(&app);
    } else {
        stop_tray(&app);
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_progress_at_the_bottom() {
        let base = tauri::image::Image::new_owned(vec![200; 32 * 32 * 4], 32, 32);
        let img = progress_icon(&base, 50);
        let at = |x: usize, y: usize| img.rgba()[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4].to_vec();
        assert_eq!(at(5, 5), vec![200; 4], "上はそのまま");
        assert_eq!(at(31, 31), vec![0x0b, 0x0b, 0x0d, 235], "残りは暗い帯");
        assert_eq!(
            at(0, 31),
            vec![0xe9, 0xee, 0xf3, 255],
            "進んだところは画面と同じ色"
        );
        assert_eq!(at(15, 24)[3], 255, "下の 1/4 が帯");
        assert_eq!(at(15, 23), vec![200; 4]);
    }

    #[test]
    fn formats_like_the_screen() {
        assert_eq!(count(1234567), "1,234,567");
        assert_eq!(count(12), "12");
        assert_eq!(bytes_text(0), "0 GB");
        assert_eq!(bytes_text(312 * 1024 * 1024), "312 MB");
        assert_eq!(bytes_text(2_588_000_000), "2.41 GB");
        assert_eq!(bytes_text(24_600 * 1024 * 1024), "24.0 GB");
    }
}
