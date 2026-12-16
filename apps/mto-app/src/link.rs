//! MTO Link（スマホ側アプリ）と AOA でつないだスマホ。
//!
//! AOA は開くたびにスマホを切り替えるので（数秒かかり、スマホの画面も出る）、つないだら
//! 抜かれるまでつながりを持ち続ける（`Links`）。画面の「機器」の一覧、同期の計画、同期は、
//! どれもこのつながりを使う（`open`）。
//!
//! - MTO Link が入っていると分かったスマホ（設定の `aoa_phones`）は、「充電のみ」でつながったら
//!   自分で AOA に切り替える（docs/device-connections.md の「AOA でつながりを持ってよいとき」）。
//!   「ファイル転送」を選んだスマホ（MTP が見える）には手を出さない。ただし Android 5.x のスマホ
//!   （MTO Link Retro、設定の `aoa_mtp_phones`）は「充電のみ」を選べないので、MTP でつながっても切り替える。
//! - 初めてのスマホは、上のバーの札の「MTO Link を入れる…」から「接続」を押してもらう（`connect_now`）。
//! - 同期していないあいだも 1 秒ごとにスマホの様子を聞く（`poll`）。答えがなければ抜かれたと見なして放す。
//!   スマホで「今回は同期しない」のあとに「今すぐ同期」が押されたら、画面に `aoa-go` を知らせる。

use crate::AppState;
use mto_core::marker;
use mto_core::storage::{DeviceStorage, Entry, SyncReport, SyncWait, WaitReply};
use mto_device::aoa::{self, AoaStorage, PairEvent, PairHost, PhoneWait};
use mto_device::targets::TargetInfo;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// スマホの様子を見る間。
const TICK: Duration = Duration::from_millis(1000);

/// AOA のつながり。中の WinUSB の付け替え（winusb-swap）は Windows のハンドルを持つので
/// `Send` にならないが、ハンドルはどのスレッドから使ってもよく、使うのは `Mutex` の中の 1 スレッドずつ。
pub struct Phone(AoaStorage);

// SAFETY: 上のとおり。AoaStorage の中の RefCell / Cell も Mutex の中でだけ触る。
unsafe impl Send for Phone {}

impl std::ops::Deref for Phone {
    type Target = AoaStorage;
    fn deref(&self) -> &AoaStorage {
        &self.0
    }
}

/// つないでいるスマホ 1 台。
struct Session {
    storage: Arc<Mutex<Phone>>,
    info: TargetInfo,
    /// 目印の ID（登録した機器なら）。登録したときに書き換える。
    marker: Option<String>,
}

/// 札（充電のみのスマホ）に出す、つなぐ様子。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    /// まだつないでいない（MTO Link が入っているか分からない）。
    None,
    /// AOA に切り替えてつないでいる。
    Connecting,
    /// USB の準備（winusb-swap のサービス）がまだ。
    Setup,
    /// つなげなかった（MTO Link が入っていない、開いていない、など）。
    Failed,
}

/// つなげなかったスマホ。挿し直す（USB のアドレスが変わる）か抜くまで、もう試さない。
struct Failed {
    /// 何が起きたか（「MTO Link を入れる…」で待っているだけなら空）。
    error: String,
    /// USB の準備（winusb-swap のサービス）がまだ。
    setup: bool,
    /// 覚えたときの USB のアドレス。つなげなかった直後はスマホが切り替わっている途中なので、落ち着いてから覚える。
    address: Option<String>,
    at: Instant,
}

impl Failed {
    fn new(error: String, setup: bool) -> Self {
        Failed {
            error,
            setup,
            address: None,
            at: Instant::now(),
        }
    }
}

/// つなげなかったあと、スマホが落ち着くまでの間（AOA に切り替わって出直すことがある）。
const SETTLE: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Links {
    sessions: Mutex<HashMap<String, Session>>,
    connecting: Mutex<HashSet<String>>,
    /// PC で「キャンセル」を押した、ペアにしている途中のスマホ。
    pair_cancel: Mutex<HashSet<String>>,
    /// つなげなかったスマホ（何が起きたか、USB の準備がまだか）。抜かれるまで、もう試さない。
    failed: Mutex<HashMap<String, Failed>>,
}

static LINKS: std::sync::OnceLock<Arc<Links>> = std::sync::OnceLock::new();
/// 画面に知らせ、設定を読み書きするため。`start` で入れる。
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

/// ペアにするときに画面に出すもの（`aoa-pair`）。
#[derive(Clone, Serialize)]
struct PairView {
    serial: String,
    name: String,
    /// 6 桁の数字。
    code: String,
    /// スマホで違う数字が入力された回数。
    wrong: u64,
}

/// アプリに 1 つのつながりの一覧。
pub fn links() -> Arc<Links> {
    LINKS.get_or_init(|| Arc::new(Links::default())).clone()
}

/// 送り先を開く（AOA はつないでいるつながりを使う）。
pub fn open(target: &str) -> io::Result<Box<dyn DeviceStorage>> {
    links().open(target)
}

fn serial_of(target: &str) -> Option<&str> {
    target.strip_prefix("aoa:")
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

impl Links {
    /// つないでいるスマホの送り先と目印（画面の「機器」の一覧に足す）。
    pub fn targets(&self) -> Vec<(TargetInfo, Option<String>)> {
        let s = self.sessions.lock().unwrap();
        let mut out: Vec<_> = s
            .values()
            .map(|x| (x.info.clone(), x.marker.clone()))
            .collect();
        out.sort_by(|a, b| a.0.target.cmp(&b.0.target));
        out
    }

    pub fn is_connected(&self, target: &str) -> bool {
        serial_of(target).is_some_and(|s| self.sessions.lock().unwrap().contains_key(s))
    }

    /// 札に出す様子。つないでいるスマホは札に出さないので None。
    pub fn state_of(&self, serial: &str) -> Option<LinkState> {
        if self.sessions.lock().unwrap().contains_key(serial) {
            return None;
        }
        if self.connecting.lock().unwrap().contains(serial) {
            return Some(LinkState::Connecting);
        }
        Some(match self.failed.lock().unwrap().get(serial) {
            Some(f) if f.setup => LinkState::Setup,
            Some(_) => LinkState::Failed,
            None => LinkState::None,
        })
    }

    pub fn failure(&self, serial: &str) -> Option<String> {
        self.failed
            .lock()
            .unwrap()
            .get(serial)
            .map(|f| f.error.clone())
            .filter(|e| !e.is_empty())
    }

    /// 登録したら、目印の ID を覚え直す。
    pub fn set_marker(&self, target: &str, id: &str) {
        if let Some(serial) = serial_of(target)
            && let Some(s) = self.sessions.lock().unwrap().get_mut(serial)
        {
            s.marker = Some(id.to_owned());
        }
    }

    /// 送り先を開く。AOA ならつないでいるつながりを使い、なければここでつなぐ。
    pub fn open(&self, target: &str) -> io::Result<Box<dyn DeviceStorage>> {
        let Some(serial) = serial_of(target) else {
            return mto_device::targets::open(target);
        };
        if let Some(s) = self.sessions.lock().unwrap().get(serial) {
            return Ok(Box::new(Shared(s.storage.clone())));
        }
        self.connect(serial)?;
        let s = self.sessions.lock().unwrap();
        let x = s.get(serial).ok_or_else(|| {
            io::Error::other(mto_core::msg!(
                "スマホと接続できませんでした",
                "Couldn’t connect to the phone"
            ))
        })?;
        Ok(Box::new(Shared(x.storage.clone())))
    }

    /// つないでいるスマホそのもの（同期の前の待ちに使う）。
    pub fn storage(&self, target: &str) -> Option<Arc<Mutex<Phone>>> {
        let serial = serial_of(target)?;
        self.sessions
            .lock()
            .unwrap()
            .get(serial)
            .map(|s| s.storage.clone())
    }

    /// つなぐ（終わるまで戻らない）。
    fn connect(&self, serial: &str) -> io::Result<()> {
        if !winusb_ready() {
            self.failed
                .lock()
                .unwrap()
                .insert(serial.to_owned(), Failed::new(String::new(), true));
            return Err(io::Error::other(mto_core::msg!(
                "USB の準備がまだです",
                "USB setup isn’t done yet"
            )));
        }
        if !self.connecting.lock().unwrap().insert(serial.to_owned()) {
            return Err(io::Error::other(mto_core::msg!(
                "スマホと接続しています",
                "Already connecting to the phone"
            )));
        }
        let r = (|| {
            let storage = AoaStorage::connect(serial)?;
            self.authenticate(&storage, serial)?;
            let p = storage.phone_info();
            remember_mtp(serial, &p.android);
            let marker = marker::read_marker(&storage).ok().flatten().map(|m| m.id);
            let info = TargetInfo {
                target: format!("aoa:{serial}"),
                stable_id: format!("aoa:{serial}"),
                transport: "aoa",
                device_name: if p.model.is_empty() {
                    "Android".into()
                } else {
                    p.model.clone()
                },
                storage_name: "MTO Link".into(),
                total_bytes: p.total,
                free_bytes: p.free,
            };
            Ok::<_, io::Error>(Session {
                storage: Arc::new(Mutex::new(Phone(storage))),
                info,
                marker,
            })
        })();
        self.connecting.lock().unwrap().remove(serial);
        match r {
            Ok(s) => {
                self.failed.lock().unwrap().remove(serial);
                self.sessions.lock().unwrap().insert(serial.to_owned(), s);
                Ok(())
            }
            Err(e) => {
                self.failed
                    .lock()
                    .unwrap()
                    .insert(serial.to_owned(), Failed::new(e.to_string(), false));
                Err(e)
            }
        }
    }

    /// 鍵で確かめ合う。ペアにしていなければ、画面に数字を出してスマホで入力してもらい、鍵を保存する。
    fn authenticate(&self, storage: &AoaStorage, serial: &str) -> io::Result<()> {
        let app = APP.get().ok_or_else(|| {
            io::Error::other(mto_core::msg!(
                "アプリの準備ができていません",
                "The app isn’t ready yet"
            ))
        })?;
        let state = app.state::<AppState>();
        let mut pc_id = String::new();
        state
            .update(|s| pc_id = s.ensure_pc_id())
            .map_err(io::Error::other)?;
        let key = state.snapshot().aoa_keys.get(serial).cloned();
        let pc_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
        let name = storage.phone_info().model;
        self.pair_cancel.lock().unwrap().remove(serial);
        let mut view: Option<PairView> = None;
        let r = storage.authenticate(PairHost {
            pc_id: &pc_id,
            pc_name: &pc_name,
            key: key.as_deref(),
            on_event: &mut |e| {
                let next = match (e, &view) {
                    (PairEvent::Code(code), _) => Some(PairView {
                        serial: serial.to_owned(),
                        name: name.clone(),
                        code,
                        wrong: 0,
                    }),
                    (PairEvent::Wrong(n), Some(v)) if n != v.wrong => Some(PairView {
                        wrong: n,
                        ..v.clone()
                    }),
                    _ => None,
                };
                if let Some(v) = next {
                    let _ = app.emit("aoa-pair", v.clone());
                    // 数字が変わったときは、アプリが前に出ていなければ Windows の通知にも出す。
                    if view.as_ref().map(|p| &p.code) != Some(&v.code) {
                        let who = if v.name.is_empty() {
                            mto_core::msg!("スマートフォン", "Phone")
                        } else {
                            v.name.clone()
                        };
                        crate::background::notify(
                            app,
                            &format!("pair:{}", v.serial),
                            &mto_core::msg!("{} とペアにする", "Pair with {}", who),
                            &format!(
                                "{} {} · {}",
                                &v.code[..3.min(v.code.len())],
                                &v.code[3.min(v.code.len())..],
                                mto_core::msg!(
                                    "スマートフォンの MTO Link に入力してください",
                                    "Enter it in MTO Link"
                                )
                            ),
                            &[],
                        );
                    }
                    view = Some(v);
                }
                !self.pair_cancel.lock().unwrap().contains(serial)
            },
        });
        if view.is_some() {
            let _ = app.emit("aoa-pair-end", serial.to_owned());
            crate::toast::hide(&format!("pair:{serial}"));
        }
        if let Some(k) = r? {
            state
                .update(|s| {
                    s.aoa_keys.insert(serial.to_owned(), k);
                })
                .map_err(io::Error::other)?;
        }
        Ok(())
    }

    /// PC の「キャンセル」：ペアにするのをやめる。
    pub fn cancel_pair(&self, serial: &str) {
        self.pair_cancel.lock().unwrap().insert(serial.to_owned());
    }

    /// もう一度つなぎに行けるようにする（USB の準備をしたあと）。
    pub fn forget_failure(&self, serial: &str) {
        self.failed.lock().unwrap().remove(serial);
    }

    /// ケーブルを挿し直すまで、つなぎに行かない（MTO Link を入れているあいだ）。
    pub fn wait_replug(&self, serial: &str) {
        self.failed.lock().unwrap().insert(
            serial.to_owned(),
            Failed {
                // 今のアドレスを覚える（すぐ挿し直しても気づけるように）。
                address: aoa::usb_addresses()
                    .into_iter()
                    .find(|(s, _)| same(s, serial))
                    .map(|(_, a)| a),
                ..Failed::new(String::new(), false)
            },
        );
    }

    /// 抜いたか挿し直したスマホは、つなげなかったことを忘れる（また試す）。
    fn forget_replugged(&self) {
        let now = aoa::usb_addresses();
        self.failed.lock().unwrap().retain(|serial, f| {
            let Some((_, addr)) = now.iter().find(|(s, _)| same(s, serial)) else {
                return false;
            };
            match &f.address {
                Some(a) => a == addr,
                None => {
                    if f.at.elapsed() >= SETTLE {
                        f.address = Some(addr.clone());
                    }
                    true
                }
            }
        });
    }

    /// つないでいるスマホをすべて放す（アプリを終えるとき）。
    pub fn close_all(&self) {
        let all: Vec<Session> = self
            .sessions
            .lock()
            .unwrap()
            .drain()
            .map(|(_, s)| s)
            .collect();
        drop(all);
    }

    fn drop_session(&self, serial: &str) {
        // 落とすと BYE を送り、WinUSB を外す。
        let s = self.sessions.lock().unwrap().remove(serial);
        drop(s);
    }
}

/// Android 5.x と答えたスマホを、MTP でつながっても切り替えるスマホとして覚える（`aoa_mtp_phones`）。
/// 6 以降と答えたスマホは外す（「Android 5.0〜10」を選んで入れたが「充電のみ」を選べるスマホ）。
fn remember_mtp(serial: &str, android: &str) {
    let Some(app) = APP.get() else {
        return;
    };
    let old = old_android(android);
    let state = app.state::<AppState>();
    let has = state
        .snapshot()
        .aoa_mtp_phones
        .iter()
        .any(|k| same(k, serial));
    if old == has {
        return;
    }
    let _ = state.update(|s| {
        if old {
            s.aoa_mtp_phones.push(serial.to_owned());
        } else {
            s.aoa_mtp_phones.retain(|k| !same(k, serial));
        }
    });
}

/// 「充電のみ」を選べない Android（5.x 以前）か。版は `Build.VERSION.RELEASE`（「5.1.1」など）。
fn old_android(release: &str) -> bool {
    release
        .split('.')
        .next()
        .and_then(|m| m.trim().parse::<u32>().ok())
        .is_some_and(|m| m < 6)
}

/// winusb-swap のサービスが入っているか（入っていなければ、管理者で動かしていないと付け替えられない）。
pub fn winusb_ready() -> bool {
    aoa::service_installed()
}

/// 裏で、MTO Link のスマホをつなぎ、つないでいるスマホの様子を見る。
pub fn start(app: AppHandle) {
    let _ = APP.set(app.clone());
    std::thread::spawn(move || {
        let mut tick = 0u64;
        loop {
            std::thread::sleep(TICK);
            if mto_device::targets::test_root().is_some() {
                continue;
            }
            let state = app.state::<AppState>();
            let links = links();
            let syncing = state.syncing.load(Ordering::SeqCst);
            let mut changed = false;

            // つないでいるスマホ：様子を聞く。答えがなければ放す。
            if !syncing {
                let serials: Vec<String> = links.sessions.lock().unwrap().keys().cloned().collect();
                for serial in serials {
                    let Some(st) = links.storage(&format!("aoa:{serial}")) else {
                        continue;
                    };
                    let r = match st.try_lock() {
                        Ok(s) => s.poll(),
                        Err(_) => continue,
                    };
                    match r {
                        Ok(PhoneWait::Go) => {
                            crate::background::aoa_go(&app, &format!("aoa:{serial}"));
                        }
                        Ok(_) => {}
                        Err(_) => {
                            links.drop_session(&serial);
                            changed = true;
                        }
                    }
                }
            }

            if changed {
                let _ = app.emit("aoa-state", ());
                crate::background::poke();
                changed = false;
            }
            // 抜いたか挿し直したスマホは、また試す（開かずに分かることだけなので、毎回見る）。
            links.forget_replugged();
            // 同期中は機器を開いて調べない（MTP で同期しているスマホを横から開かない）。2 秒に 1 回。
            tick += 1;
            if syncing || !tick.is_multiple_of(2) {
                continue;
            }
            // MTO Link のスマホが「充電のみ」でつながったら、AOA に切り替えてつなぐ。
            // 前のつながりのあと、アクセサリーモードのまま残っているスマホもつなぎ直す。
            let charging: Vec<String> = aoa::list_charging_phones()
                .into_iter()
                .map(|p| p.serial)
                .collect();
            // Android 5.x のスマホ（MTO Link Retro）は「充電のみ」を選べないので、MTP でつながっても切り替える。
            let settings = state.snapshot();
            let (accessory, mtp): (Vec<_>, Vec<_>) =
                aoa::list_phones().into_iter().partition(|p| p.accessory);
            let accessory = accessory.into_iter().map(|p| p.serial);
            let mtp = mtp
                .into_iter()
                .map(|p| p.serial)
                .filter(|s| settings.aoa_mtp_phones.iter().any(|k| same(k, s)));
            let known = settings.aoa_phones;
            for serial in charging.into_iter().chain(accessory).chain(mtp) {
                if !known.iter().any(|k| same(k, &serial))
                    || links.sessions.lock().unwrap().contains_key(&serial)
                    || links.connecting.lock().unwrap().contains(&serial)
                    || links.failed.lock().unwrap().contains_key(&serial)
                {
                    continue;
                }
                let links = links.clone();
                let app = app.clone();
                std::thread::spawn(move || {
                    let _ = app.emit("aoa-state", ());
                    crate::background::poke();
                    let _ = links.connect(&serial);
                    let _ = app.emit("aoa-state", ());
                    crate::background::poke();
                });
            }
            if changed {
                let _ = app.emit("aoa-state", ());
                crate::background::poke();
            }
        }
    });
}

/// つないでいるスマホを、ほかの送り先と同じように使うための包み。
struct Shared(Arc<Mutex<Phone>>);

impl Shared {
    fn with<T>(&self, f: impl FnOnce(&AoaStorage) -> T) -> T {
        f(&self.0.lock().unwrap())
    }
}

impl DeviceStorage for Shared {
    fn label(&self) -> String {
        self.with(|s| s.label())
    }
    fn leaves_partial_files(&self) -> bool {
        self.with(|s| s.leaves_partial_files())
    }
    fn free_bytes(&self) -> Option<u64> {
        self.with(|s| s.free_bytes())
    }
    fn list(&self, dir: &[String]) -> io::Result<Vec<Entry>> {
        self.with(|s| s.list(dir))
    }
    fn create_dir_all(&self, dir: &[String]) -> io::Result<()> {
        self.with(|s| s.create_dir_all(dir))
    }
    fn write_file(&self, path: &[String], src: &mut dyn Read, size: u64) -> io::Result<()> {
        self.with(|s| s.write_file(path, src, size))
    }
    fn write_from_file_with(
        &self,
        path: &[String],
        src: &Path,
        size: u64,
        on_bytes: &mut dyn FnMut(u64),
    ) -> io::Result<()> {
        self.with(|s| s.write_from_file_with(path, src, size, on_bytes))
    }
    fn write_from_file(&self, path: &[String], src: &Path, size: u64) -> io::Result<()> {
        self.with(|s| s.write_from_file(path, src, size))
    }
    fn read_file(&self, path: &[String]) -> io::Result<Vec<u8>> {
        self.with(|s| s.read_file(path))
    }
    fn remove(&self, path: &[String]) -> io::Result<()> {
        self.with(|s| s.remove(path))
    }
    fn exists(&self, path: &[String]) -> io::Result<bool> {
        self.with(|s| s.exists(path))
    }
    fn ask_pending_consent(&self) -> io::Result<Option<(usize, bool)>> {
        self.with(|s| s.ask_pending_consent())
    }
    fn begin_sync(
        &self,
        pc: &str,
        now: bool,
        on_wait: &mut dyn FnMut(&SyncWait) -> WaitReply,
    ) -> io::Result<bool> {
        self.with(|s| s.begin_sync(pc, now, on_wait))
    }
    fn report_sync(&self, report: &SyncReport) -> bool {
        self.with(|s| s.report_sync(report))
    }
    fn write_bytes(&self, path: &[String], data: &[u8]) -> io::Result<()> {
        self.with(|s| s.write_bytes(path, data))
    }
}

#[cfg(test)]
mod tests {
    use super::old_android;

    #[test]
    fn old_android_is_before_6() {
        assert!(old_android("5.1.1"));
        assert!(old_android("5.0"));
        assert!(old_android("4.4.2"));
        assert!(!old_android("6.0.1"));
        assert!(!old_android("10"));
        assert!(!old_android("16"));
        assert!(!old_android(""));
    }
}
