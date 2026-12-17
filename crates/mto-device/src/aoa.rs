//! AOA 経路（docs/aoa-route.md）。
//!
//! Android スマホを AOA（Android Open Accessory）に切り替え、aoa-link の上で MTO のファイル操作の
//! 約束（版 4。`PROTOCOL`）を話す。スマホ側は MTO のアプリ（apps/mto-android）。
//!
//! Windows では、スマホに一時的に WinUSB を付ける必要がある（winusb-swap）。
//! - winusb-swap のサービス（`winusb-swap-MusicTakeOut`）が入っていれば、それに頼む。
//! - 入っていなければ、このプロセスが自分で付け替える（管理者で動かす必要がある）。
//!
//! つながっているあいだは、アクセサリーの機器に WinUSB を付けたままにする。外すと USB が
//! つなぎ直され、スマホがアクセサリーモードを抜けることがある。

use aoa_link::{Event, Identity, Link, accessory};
use mto_core::storage::{DeviceStorage, Entry, SyncReport, SyncWait, WaitReply};
use nusb::{DeviceInfo, MaybeFuture};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::io::{self, Read};
use std::path::Path;
use std::time::{Duration, Instant};

/// aoa-link のハンドシェイクで名乗るアプリ ID（スマホ側アプリと同じ）。
pub const APP_ID: &str = "dev.capitata.mto";
/// winusb-swap のアプリ名（サービスは `winusb-swap-MusicTakeOut`）。
pub const SWAP_APP: &str = "MusicTakeOut";
/// ファイル操作の約束の版。2 で `hello`（同期の前の待ち時間）と `status`（進み具合）を足した。
/// 3 で同期の前の待ちを `poll` / `decide` にした。4 でペアにすること（`auth_*` / `pair_*`）を足した。
pub const PROTOCOL: u64 = 4;
/// つないでよいスマホ側アプリの、いちばん古い約束の版。ペアにしないスマホとはつながない。
const MIN_PROTOCOL: u64 = 4;

/// 切り替えのときにスマホに伝える名前。スマホ側アプリの `accessory_filter.xml` と合わせる。
pub fn identity() -> Identity {
    Identity {
        manufacturer: "Capitata".into(),
        model: "MusicTakeOut".into(),
        description: "Music Take-Out".into(),
        version: "1".into(),
        uri: "https://github.com/Capitata-dev".into(),
        serial: "0".into(),
    }
}

/// ハンドシェイクを待つ長さ。初めての機器では、スマホで「このアプリで開くか」を選んでもらう時間も要る。
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(60);
/// すでにアクセサリーモードのとき、待っているはずのスマホ側アプリの応答を待つ長さ。
/// すでにあったアクセサリーに WinUSB を付けてから、残るかを見るまでの間。
const SETTLE: Duration = Duration::from_millis(1500);
const RECONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// ふつうの要求の答えを待つ長さ。
const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);
/// 削除の確認（スマホで利用者が答える）を待つ長さ。スマホ側は 5 分で諦める。
const CONSENT_TIMEOUT: Duration = Duration::from_secs(330);
/// 進み具合（`status`）と待ちの様子（`poll`）の答えを待つ長さ。
const STATUS_TIMEOUT: Duration = Duration::from_secs(10);
/// ファイルを送るときの 1 回の大きさ。
const CHUNK: usize = 1 << 20;

/// つながっている Android スマホ（AOA に切り替える前の MTP の機器か、切り替え後のアクセサリー）。
#[derive(Debug, Clone)]
pub struct Phone {
    pub serial: String,
    pub instance_id: String,
    /// 製品名（分からなければ空）。
    pub product: String,
    /// すでにアクセサリーモードか。
    pub accessory: bool,
}

/// winusb-swap のサービス（`winusb-swap-MusicTakeOut`）が入っているか。入っていなければ、
/// 管理者で動かしていないと WinUSB を付け替えられない。
pub fn service_installed() -> bool {
    winusb_swap::client::service_installed(SWAP_APP)
}

/// AOA で使えそうなスマホの一覧。MTP のインターフェース（クラス 6）を持つ USB 機器と、
/// アクセサリーモードの機器（ドライバーがないので Windows の一覧から探す）。
pub fn list_phones() -> Vec<Phone> {
    let mut out = Vec::new();
    for id in winusb_swap::android_accessories() {
        if let Some(serial) = serial_of(&id) {
            out.push(Phone {
                serial,
                instance_id: id,
                product: String::new(),
                accessory: true,
            });
        }
    }
    if let Ok(devices) = nusb::list_devices().wait() {
        for d in devices {
            let Some(serial) = d.serial_number().map(str::to_owned) else {
                continue;
            };
            if out.iter().any(|p| p.serial.eq_ignore_ascii_case(&serial)) {
                continue;
            }
            let accessory = accessory::is_accessory(&d);
            if accessory || d.interfaces().any(|i| i.class() == 6) {
                out.push(Phone {
                    serial,
                    instance_id: d.instance_id().to_string_lossy().into_owned(),
                    product: d.product_string().unwrap_or_default().to_owned(),
                    accessory,
                });
            }
        }
    }
    out
}

/// 主な Android スマホのメーカーの USB ベンダー ID。
/// ソニーは Xperia の 0x0fce だけ。0x054c は FeliCa の読み取り機（PaSoRi）やゲーム機のコントローラーで、スマホではない。
const ANDROID_VENDORS: &[u16] = &[
    0x18d1, // Google
    0x04e8, // Samsung
    0x0fce, // Sony
    0x04dd, // Sharp
    0x2717, // Xiaomi
    0x2a70, // OnePlus
    0x22d9, // OPPO
    0x22b8, // Motorola
    0x1004, // LG
    0x12d1, // Huawei
    0x0b05, // ASUS
    0x0bb4, // HTC
    0x1bbb, // TCL
    0x2d95, // vivo
    0x0489, // FCNT（arrows）
    0x0409, // NEC
    0x04c5, // 富士通
    0x0482, // 京セラ
];

/// スマホが充電だけのときには出さない USB のクラス（音声・HID・プリンター・ハブ・スマートカード・映像・無線）。
const NOT_PHONE_CLASSES: &[u8] = &[0x01, 0x03, 0x07, 0x09, 0x0b, 0x0e, 0xe0];

/// 充電のためだけにつないだらしいスマホ（ファイル転送を選んでいない）。
/// Android のメーカーの USB 機器で、USB ストレージ（クラス 8）を出しておらず、MTP（クラス 6）を出していても
/// ストレージが 1 つも見えないもの。Pixel などは「データ転送なし」でも MTP のインターフェースを出したままにし、
/// ストレージを見せないだけなので、インターフェースだけでは見分けられない。
pub fn list_charging_phones() -> Vec<Phone> {
    let Ok(devices) = nusb::list_devices().wait() else {
        return Vec::new();
    };
    let devices: Vec<_> = devices
        .filter(|d| ANDROID_VENDORS.contains(&d.vendor_id()))
        .filter(|d| !accessory::is_accessory(d))
        .collect();
    // MTP を出しているスマホだけ、ストレージが見えるかを調べる。
    let mtp: Vec<String> = devices
        .iter()
        .filter(|d| d.interfaces().any(|i| i.class() == 6))
        .filter_map(|d| d.serial_number().map(str::to_owned))
        .collect();
    let with_storage = if mtp.is_empty() {
        Vec::new()
    } else {
        mtp_serials_with_storage(&mtp)
    };
    devices
        .into_iter()
        .filter(|d| !d.interfaces().any(|i| i.class() == 8))
        .filter(|d| {
            !d.interfaces().any(|i| i.class() == 6)
                || d.serial_number()
                    .is_some_and(|s| !with_storage.iter().any(|w| w.eq_ignore_ascii_case(s)))
        })
        // 同じメーカーのほかの USB 機器（キーボード・マウス・プリンター・ハブ・カメラ・カードの読み取り機など）を除く。
        .filter(|d| {
            !d.interfaces()
                .any(|i| NOT_PHONE_CLASSES.contains(&i.class()))
        })
        .filter_map(|d| {
            Some(Phone {
                serial: d.serial_number()?.to_owned(),
                instance_id: d.instance_id().to_string_lossy().into_owned(),
                product: d.product_string().unwrap_or_default().to_owned(),
                accessory: false,
            })
        })
        .collect()
}

/// Android のメーカーの USB 機器のシリアル番号と、USB での場所（バスとアドレス）。
/// アドレスは挿し直すたびに変わるので、挿し直したかどうかを見分けるのに使う。開かずに分かることだけ。
pub fn usb_addresses() -> Vec<(String, String)> {
    let Ok(devices) = nusb::list_devices().wait() else {
        return Vec::new();
    };
    devices
        .filter(|d| ANDROID_VENDORS.contains(&d.vendor_id()) || accessory::is_accessory(d))
        .filter_map(|d| {
            let serial = d.serial_number()?.to_owned();
            Some((serial, format!("{}/{}", d.bus_id(), d.device_address())))
        })
        .collect()
}

/// `serials` のうち、MTP でストレージが 1 つ以上見えている機器のシリアル番号（WPD の ID の `#<シリアル番号>#` から取る）。
/// 開くのはそのスマホの WPD 機器だけ。ほかの機器（USB ストレージの DAP など）は、開くと長く止まることがある。
fn mtp_serials_with_storage(serials: &[String]) -> Vec<String> {
    let Ok(devices) = crate::mtp::list_devices() else {
        return Vec::new();
    };
    devices
        .into_iter()
        .filter_map(|d| Some((pnp_serial(&d.pnp_id)?, d)))
        .filter(|(s, _)| serials.iter().any(|x| x.eq_ignore_ascii_case(s)))
        .filter(|(_, d)| {
            crate::mtp::Device::open(&d.pnp_id)
                .and_then(|dev| dev.storages())
                .is_ok_and(|s| !s.is_empty())
        })
        .map(|(s, _)| s)
        .collect()
}

/// MTP の機器の ID（`\\?\usb#vid_18d1&pid_4ee1#<シリアル番号>#{...}`）の 3 つ目の区切り。
/// 小文字にしてあるので、比べるときは大文字と小文字を区別しない。
fn pnp_serial(pnp_id: &str) -> Option<String> {
    let id = pnp_id.to_ascii_lowercase();
    let rest = id.split("usb#vid_").nth(1)?;
    rest.split('#').nth(1).map(str::to_owned)
}

/// MTP でつながっているスマホ（`mtp:<機器の ID>|<ストレージ>` の機器の ID）の USB のシリアル番号。
/// ADB も出しているスマホは複合デバイスで、機器の ID にシリアル番号が入らないので、
/// ベンダー ID とプロダクト ID が同じスマホが 1 台だけのときに、そのスマホとする。
pub fn serial_of_mtp(pnp_id: &str) -> Option<String> {
    let phones: Vec<Phone> = list_phones().into_iter().filter(|p| !p.accessory).collect();
    if let Some(s) = pnp_serial(pnp_id)
        && let Some(p) = phones.iter().find(|p| p.serial.eq_ignore_ascii_case(&s))
    {
        return Some(p.serial.clone());
    }
    let id = pnp_id.to_ascii_lowercase();
    let vid_pid = id.split("usb#").nth(1)?.get(..17)?.to_owned(); // vid_xxxx&pid_yyyy
    let mut same = phones
        .into_iter()
        .filter(|p| p.instance_id.to_ascii_lowercase().contains(&vid_pid));
    match (same.next(), same.next()) {
        (Some(p), None) => Some(p.serial),
        _ => None,
    }
}

/// `MTO_AOA_TRACE=1` のとき、接続の各段階の時刻を標準エラーに出す（10 秒の期限の調査用）。
fn trace(what: &str) {
    use std::sync::OnceLock;
    static START: OnceLock<Option<Instant>> = OnceLock::new();
    if let Some(t) = START.get_or_init(|| std::env::var_os("MTO_AOA_TRACE").map(|_| Instant::now()))
    {
        eprintln!("[aoa {:>6} ms] {what}", t.elapsed().as_millis());
    }
}

fn serial_of(instance_id: &str) -> Option<String> {
    instance_id.rsplit('\\').next().map(str::to_owned)
}

enum Held {
    Local(#[allow(dead_code)] winusb_swap::Swap),
    Remote(#[allow(dead_code)] winusb_swap::client::RemoteSwap),
}

fn swap_err(e: winusb_swap::Error) -> io::Error {
    io::Error::other(mto_core::msg!(
        "WinUSB の付け替えに失敗しました: {e}",
        "Couldn’t switch the driver to WinUSB: {e}"
    ))
}

fn link_err(e: aoa_link::Error) -> io::Error {
    match e {
        aoa_link::Error::Timeout => io::Error::new(
            io::ErrorKind::TimedOut,
            mto_core::msg!("スマホから応答がありません", "No response from the phone"),
        ),
        aoa_link::Error::Closed => io::Error::new(
            io::ErrorKind::ConnectionAborted,
            mto_core::msg!("スマホとの接続が切れました", "Lost connection to the phone"),
        ),
        aoa_link::Error::Io(e) => e,
        other => io::Error::other(other.to_string()),
    }
}

/// 機器に WinUSB を付け、nusb から見えるまで待つ。
fn hold(instance_id: &str, via_service: bool) -> io::Result<(Held, DeviceInfo)> {
    trace(&format!("WinUSB を付け始める {instance_id}"));
    let held = if via_service {
        Held::Remote(
            winusb_swap::client::swap_via_service(SWAP_APP, instance_id).map_err(swap_err)?,
        )
    } else {
        let s = winusb_swap::swap(instance_id, SWAP_APP).map_err(swap_err)?;
        s.wait_device_path(Duration::from_secs(15))
            .map_err(swap_err)?;
        Held::Local(s)
    };
    trace("WinUSB を付け終えた");
    let t = Instant::now();
    loop {
        if let Ok(mut list) = nusb::list_devices().wait()
            && let Some(d) = list.find(|d| {
                d.instance_id()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(instance_id)
                    && d.driver().is_some_and(|x| x.eq_ignore_ascii_case("winusb"))
            })
        {
            trace("nusb から見えた");
            return Ok((held, d));
        }
        if t.elapsed() > Duration::from_secs(10) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                mto_core::msg!(
                    "WinUSB を付けた機器が見えません",
                    "Can’t see the device after switching to WinUSB"
                ),
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn wait_accessory(serial: &str, timeout: Duration) -> Option<String> {
    let t = Instant::now();
    loop {
        let found = winusb_swap::android_accessories()
            .into_iter()
            .find(|id| serial_of(id).is_some_and(|s| s.eq_ignore_ascii_case(serial)));
        if found.is_some() || t.elapsed() > timeout {
            trace(&format!("アクセサリー: {found:?}"));
            return found;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// アクセサリーモードでない（MTP などの）スマホが現れるのを待ち、その機器インスタンス ID を返す。
fn wait_phone(serial: &str, timeout: Duration) -> io::Result<String> {
    let t = Instant::now();
    loop {
        if let Some(p) = list_phones()
            .into_iter()
            .find(|p| p.serial.eq_ignore_ascii_case(serial) && !p.accessory)
        {
            trace(&format!("スマホが戻った: {}", p.instance_id));
            return Ok(p.instance_id);
        }
        if t.elapsed() > timeout {
            return Err(not_accessory());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn usb_err(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

fn not_accessory() -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        mto_core::msg!(
            "スマホがアクセサリーモードになりません",
            "The phone didn’t switch to accessory mode"
        ),
    )
}

/// 機器（MTP でもアクセサリーでもよい）に、アクセサリーモードへの切り替えを要求する。
fn kick(instance_id: &str, via_service: bool) -> io::Result<()> {
    let (_held, info) = hold(instance_id, via_service)?;
    let device = info.open().wait().map_err(usb_err)?;
    let interface = device.claim_interface(0).wait().map_err(usb_err)?;
    trace("切り替えを要求する");
    accessory::start(&interface, &identity()).map_err(|e| match e {
        aoa_link::Error::NotSupported => io::Error::new(
            io::ErrorKind::Unsupported,
            mto_core::msg!(
                "このスマホは AOA に対応していません",
                "This phone doesn’t support AOA"
            ),
        ),
        other => link_err(other),
    })?;
    trace("切り替えの要求が通った");
    drop(interface);
    drop(device);
    drop(_held);
    trace("元の機器の WinUSB を外し終えた");
    Ok(())
}

/// アクセサリーの機器に WinUSB を付け、スマホ側アプリとハンドシェイクする。
fn attach(
    instance_id: &str,
    via_service: bool,
    timeout: Duration,
    settle: bool,
) -> io::Result<(Held, nusb::Device, Link)> {
    let (held, info) = hold(instance_id, via_service)?;
    if settle {
        // すでにあったアクセサリーに WinUSB を付けると、USB が構成し直される。切り替えから
        // 10 秒を過ぎていれば、Android はそこでアクセサリーモードを終える（AOSP の
        // UsbDeviceManager）。ハンドシェイクの途中で切れないよう、残るかを見てから始める。
        std::thread::sleep(SETTLE);
        if !winusb_swap::android_accessories()
            .iter()
            .any(|id| id.eq_ignore_ascii_case(instance_id))
        {
            trace("アクセサリーモードが終わった");
            return Err(io::Error::new(
                io::ErrorKind::ConnectionReset,
                mto_core::msg!(
                    "スマホがアクセサリーモードを終えました",
                    "The phone left accessory mode"
                ),
            ));
        }
    }
    let device = info.open().wait().map_err(usb_err)?;
    trace("ハンドシェイクを始める");
    let link = Link::open(&device, APP_ID, timeout).map_err(|e| match e {
        aoa_link::Error::Timeout => io::Error::new(
            io::ErrorKind::TimedOut,
            mto_core::msg!("スマホの MTO アプリが応答しません。アプリが入っているか、スマホの画面を確かめてください", "MTO Link isn’t responding. Check that it’s installed and look at the phone’s screen."),
        ),
        other => link_err(other),
    })?;
    trace("ハンドシェイクが済んだ");
    Ok((held, device, link))
}

/// AOA でつないだスマホの保存領域。`Music/` は MediaStore、`.mto/` はスマホ側アプリの中に置かれる。
/// 落とすと BYE を送り、WinUSB を外す（USB が構成し直されるので、切り替えから 10 秒を過ぎていれば、
/// スマホはアクセサリーモードを終えて充電に戻る）。
pub struct AoaStorage {
    // 落とす順: つながり → 機器 → WinUSB。
    link: RefCell<Option<Link>>,
    _device: nusb::Device,
    _held: Held,
    next_stream: Cell<u32>,
    serial: String,
    info: Value,
}

/// スマホの側の待ちの様子（`poll` の答え）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneWait {
    /// 同期を頼まれていない。
    Idle,
    /// 数えている（残りのミリ秒）。
    Waiting(u64),
    /// 「今回は同期しない」。
    Skipped,
    /// 始めてよい（数え終えたか、「今すぐ同期」が押された）。
    Go,
}

/// スマホの情報（`info` の答え）。
#[derive(Debug, Clone)]
pub struct PhoneInfo {
    pub model: String,
    pub manufacturer: String,
    pub android: String,
    pub app: String,
    pub free: u64,
    pub total: u64,
    /// 音楽の読み取りの許可があるか。ないと、ほかの経路で入れた曲が見えない。
    pub read_media: bool,
}

enum Body<'a> {
    None,
    Bytes(&'a [u8]),
    File(&'a Path),
}

impl AoaStorage {
    /// シリアル番号のスマホを AOA に切り替えてつなぐ。
    pub fn connect(serial: &str) -> io::Result<Self> {
        let via_service = winusb_swap::client::service_installed(SWAP_APP);
        trace(&format!("接続を始める（サービス経由: {via_service}）"));
        let (held, device, link) = match wait_accessory(serial, Duration::ZERO) {
            // すでにアクセサリーモード: 前の同期のあと、スマホ側アプリが待っているはず。
            // 応答がなければ（アプリが終わっていたら）、もう一度切り替えを要求して Android にアプリを起こしてもらう。
            Some(id) => match attach(&id, via_service, RECONNECT_TIMEOUT, true) {
                Ok(x) => x,
                Err(e) => {
                    trace(&format!("アクセサリーのままつなげない: {e}"));
                    // WinUSB を付けると USB が構成し直される。切り替えから 10 秒を過ぎていれば、
                    // Android はアクセサリーモードを終えて充電に戻る（AOSP の UsbDeviceManager）。
                    // たいていはこれなので、戻った機器（MTP）に切り替えを要求する。戻ってこなければ
                    // （スマホ側アプリが終わっていただけなら）、アクセサリーの機器に要求し直す。
                    let target = match wait_phone(serial, Duration::from_secs(5)) {
                        Ok(phone) => phone,
                        Err(_) => {
                            wait_accessory(serial, Duration::ZERO).ok_or_else(not_accessory)?
                        }
                    };
                    kick(&target, via_service)?;
                    // 切り替えの要求で USB がつなぎ直されるので、いったん消えるのを待つ。
                    std::thread::sleep(Duration::from_secs(2));
                    let id = wait_accessory(serial, Duration::from_secs(15))
                        .ok_or_else(not_accessory)?;
                    attach(&id, via_service, HANDSHAKE_TIMEOUT, false)?
                }
            },
            None => {
                // 前の同期の終わりで USB がつなぎ直されている途中かもしれないので、少し待つ。
                let phone = wait_phone(serial, Duration::from_secs(10)).map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        mto_core::msg!(
                            "スマホ（シリアル番号 {serial}）が見つかりません",
                            "Can’t find the phone (serial {serial})"
                        ),
                    )
                })?;
                kick(&phone, via_service)?;
                let id =
                    wait_accessory(serial, Duration::from_secs(15)).ok_or_else(not_accessory)?;
                attach(&id, via_service, HANDSHAKE_TIMEOUT, false)?
            }
        };
        let mut s = Self {
            link: RefCell::new(Some(link)),
            _device: device,
            _held: held,
            next_stream: Cell::new(1),
            serial: serial.to_owned(),
            info: Value::Null,
        };
        let (info, _) = s.call(json!({"op": "info"}), Body::None, ANSWER_TIMEOUT)?;
        if !(MIN_PROTOCOL..=PROTOCOL).contains(&info["protocol"].as_u64().unwrap_or(0)) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                mto_core::msg!(
                    "スマホの MTO アプリの約束の版が違います（{}）。アプリを更新してください",
                    "MTO Link on the phone uses a different protocol version ({}). Update the app.",
                    info["protocol"]
                ),
            ));
        }
        s.info = info;
        Ok(s)
    }

    /// 同期の前の待ち（`hello` のあと）がどこまで進んだかを聞く。同期していないときに聞くと、
    /// スマホで「今回は同期しない」のあとに「今すぐ同期」が押されたか（`Go`）が分かる。
    pub fn poll(&self) -> io::Result<PhoneWait> {
        if self.protocol() < 3 {
            return Ok(PhoneWait::Idle);
        }
        let (a, _) = self.call(json!({"op": "poll"}), Body::None, STATUS_TIMEOUT)?;
        Ok(match a["state"].as_str().unwrap_or_default() {
            "go" => PhoneWait::Go,
            "skipped" => PhoneWait::Skipped,
            "waiting" => PhoneWait::Waiting(a["left_ms"].as_u64().unwrap_or(0)),
            _ => PhoneWait::Idle,
        })
    }

    /// PC の側の「今すぐ同期」（true）と「今回は同期しない」（false）をスマホに伝える。
    pub fn decide(&self, go: bool) -> io::Result<()> {
        self.call(
            json!({"op": "decide", "go": go}),
            Body::None,
            STATUS_TIMEOUT,
        )
        .map(|_| ())
    }

    /// スマホ側アプリの約束の版。
    pub fn protocol(&self) -> u64 {
        self.info["protocol"].as_u64().unwrap_or(0)
    }

    pub fn serial(&self) -> &str {
        &self.serial
    }

    /// つないだときのスマホの情報。
    pub fn phone_info(&self) -> PhoneInfo {
        let i = &self.info;
        let s = |k: &str| i[k].as_str().unwrap_or_default().to_owned();
        PhoneInfo {
            model: s("model"),
            manufacturer: s("manufacturer"),
            android: s("android"),
            app: s("app"),
            free: i["free"].as_u64().unwrap_or(0),
            total: i["total"].as_u64().unwrap_or(0),
            read_media: i["read_media"].as_bool().unwrap_or(false),
        }
    }

    /// 試験用: `list` の答えをそのまま返す（`own` も含む）。
    pub fn list_raw(&self, dir: &[String]) -> io::Result<Value> {
        self.call(
            json!({"op": "list", "path": dir}),
            Body::None,
            ANSWER_TIMEOUT,
        )
        .map(|(a, _)| a)
    }

    /// ほかの経路で入れたファイルの削除を、スマホでまとめて 1 回確かめてもらう。
    /// 返り値は（確かめたファイルの数, 許可されたか）。確かめるものがなければ (0, false)。
    pub fn ask_consent(&self) -> io::Result<(usize, bool)> {
        let (a, _) = self.call(json!({"op": "consent"}), Body::None, CONSENT_TIMEOUT)?;
        Ok((
            a["asked"].as_u64().unwrap_or(0) as usize,
            a["granted"].as_bool().unwrap_or(false),
        ))
    }

    /// 要求を 1 つ送り、答えの見出しと中身を受け取る。
    fn call(
        &self,
        header: Value,
        body: Body<'_>,
        timeout: Duration,
    ) -> io::Result<(Value, Vec<u8>)> {
        let mut guard = self.link.borrow_mut();
        let link = guard.as_mut().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::ConnectionAborted,
                mto_core::msg!("スマホとの接続が切れました", "Lost connection to the phone"),
            )
        })?;
        let stream = self.next_stream.get();
        self.next_stream.set(stream.wrapping_add(1).max(1));

        let result = (|| {
            let tx = &mut link.sender;
            tx.send(stream, header.to_string().as_bytes())
                .map_err(link_err)?;
            match body {
                Body::None => {}
                Body::Bytes(b) => tx.send(stream, b).map_err(link_err)?,
                Body::File(p) => {
                    let mut f = std::fs::File::open(p)?;
                    let mut buf = vec![0u8; CHUNK];
                    loop {
                        let n = f.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        tx.send(stream, &buf[..n]).map_err(link_err)?;
                    }
                }
            }
            tx.end(stream).map_err(link_err)?;

            let deadline = Instant::now() + timeout;
            let mut answer: Option<Value> = None;
            let mut data = Vec::new();
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        mto_core::msg!("スマホから答えがありません", "No reply from the phone"),
                    ));
                }
                match link.receiver.recv(left).map_err(link_err)? {
                    None => continue,
                    Some(Event::Data { stream: s, payload }) if s == stream => {
                        if answer.is_none() {
                            answer = Some(serde_json::from_slice(&payload).map_err(|e| {
                                io::Error::new(
                                    io::ErrorKind::InvalidData,
                                    mto_core::msg!(
                                        "スマホの答えが読めません: {e}",
                                        "Can’t read the phone’s reply: {e}"
                                    ),
                                )
                            })?);
                        } else {
                            data.extend_from_slice(&payload);
                        }
                    }
                    Some(Event::End { stream: s }) if s == stream => break,
                    Some(Event::Bye { reason }) => {
                        return Err(io::Error::new(
                            io::ErrorKind::ConnectionAborted,
                            mto_core::msg!(
                                "スマホが接続を終了しました: {reason}",
                                "The phone closed the connection: {reason}"
                            ),
                        ));
                    }
                    Some(_) => {} // ほかのストリームの残り
                }
            }
            let answer = answer.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    mto_core::msg!("スマホの答えが空です", "The phone’s reply was empty"),
                )
            })?;
            if answer["ok"].as_bool() != Some(true) {
                return Err(answer_error(&answer));
            }
            Ok((answer, data))
        })();
        // つながりが壊れたら、もう使わない。
        if let Err(e) = &result
            && matches!(
                e.kind(),
                io::ErrorKind::ConnectionAborted | io::ErrorKind::TimedOut
            )
        {
            *guard = None;
        }
        result
    }

    fn write(&self, path: &[String], size: u64, sha256: String, body: Body<'_>) -> io::Result<()> {
        self.call(
            json!({"op": "write", "path": path, "size": size, "sha256": sha256}),
            body,
            ANSWER_TIMEOUT,
        )
        .map(|_| ())
    }
}

/// `read` の答えの `size` と、届いた中身の大きさを比べる。スマホは中身を少しずつ送るので、
/// 読み出しが途中で失敗すると、見出しの大きさより短いまま終わる。そのまま使うと壊れたファイルになる。
fn check_read_size(answer: &Value, got: usize) -> io::Result<()> {
    match answer["size"].as_u64() {
        Some(want) if want != got as u64 => Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            mto_core::msg!(
                "スマホから読んだファイルが途中で切れました（{got} / {want} バイト）",
                "The file read from the phone was cut short ({got} of {want} bytes)"
            ),
        )),
        _ => Ok(()),
    }
}

/// 6 桁の数字（000000〜999999）を偏りなく作る。`u32 % 1_000_000` のままだと、
/// 2^32 が 1_000_000 で割り切れないぶん、小さい数字がわずかに出やすくなる。
fn pairing_code() -> io::Result<String> {
    // 1_000_000 の倍数のうち、u32 に収まる最大のもの。これ以上の値は捨てて引き直す。
    const LIMIT: u32 = u32::MAX - (u32::MAX % 1_000_000);
    loop {
        let r = random(4)?;
        let v = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
        if v < LIMIT {
            return Ok(format!("{:06}", v % 1_000_000));
        }
    }
}

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// HMAC-SHA256（RFC 2104）。
fn hmac(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let pad = |x: u8| k.map(|b| b ^ x);
    let inner = Sha256::new()
        .chain_update(pad(0x36))
        .chain_update(msg)
        .finalize();
    Sha256::new()
        .chain_update(pad(0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

fn random(n: usize) -> io::Result<Vec<u8>> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|e| {
        io::Error::other(mto_core::msg!(
            "乱数を作れません: {e}",
            "Can’t generate random numbers: {e}"
        ))
    })?;
    Ok(b)
}

/// ペアにするときの知らせ。
#[derive(Debug, Clone)]
pub enum PairEvent {
    /// 数字を出した（6 桁）。違えすぎて出し直したときも来る。
    Code(String),
    /// スマホで違う数字が入力された（何回目か）。
    Wrong(u64),
}

/// ペアにするときに PC の側で要るもの。
pub struct PairHost<'a> {
    /// この PC の ID（`Settings::pc_id`）。
    pub pc_id: &'a str,
    /// スマホに見せる PC の名前。
    pub pc_name: &'a str,
    /// このスマホの鍵（前にペアにしていれば）。
    pub key: Option<&'a str>,
    /// 知らせを受け取る。false を返すとペアにするのをやめる（PC の「キャンセル」）。
    pub on_event: &'a mut dyn FnMut(PairEvent) -> bool,
}

/// つないで、設定ファイル（`Settings::default_path`）の鍵で確かめ合う。ペアにしていなければ、
/// 標準エラーに数字を出してスマホで入力してもらい、新しい鍵を設定ファイルに書く（コマンドラインと
/// `targets::open` 用。画面のアプリは自分の設定を使って [`AoaStorage::authenticate`] を呼ぶ）。
pub fn connect_paired(serial: &str) -> io::Result<AoaStorage> {
    use mto_core::settings::Settings;
    let s = AoaStorage::connect(serial)?;
    let path = Settings::default_path();
    let mut settings = Settings::load_from(&path)?;
    let pc_id = settings.ensure_pc_id();
    let key = settings.aoa_keys.get(serial).cloned();
    let pc_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
    let new = s.authenticate(PairHost {
        pc_id: &pc_id,
        pc_name: &pc_name,
        key: key.as_deref(),
        on_event: &mut |e| {
            match e {
                PairEvent::Code(c) => eprintln!(
                    "スマホの MTO Link に、この数字を入力してください: {} {}",
                    &c[..3],
                    &c[3..]
                ),
                PairEvent::Wrong(n) if n > 0 => eprintln!("数字が違いました（{n} 回目）。"),
                PairEvent::Wrong(_) => {}
            }
            true
        },
    })?;
    if let Some(k) = new {
        settings.aoa_keys.insert(serial.to_owned(), k);
        settings.save_to(&path)?;
    } else if settings.pc_id.as_deref() != Some(pc_id.as_str()) {
        settings.save_to(&path)?;
    }
    Ok(s)
}

/// ペアにする・確かめるのが、キャンセルで終わった。
pub fn pair_canceled(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::Interrupted
}

impl AoaStorage {
    /// 鍵で確かめ合う。鍵がない・スマホが覚えていない・合わないときは、ペアにし直す
    /// （PC に数字を出し、スマホで入力してもらう）。新しくペアにしたら、その鍵（16 進）を返す。
    pub fn authenticate(&self, host: PairHost<'_>) -> io::Result<Option<String>> {
        if let Some(key) = host.key.and_then(unhex)
            && self.auth(host.pc_id, &key)?
        {
            return Ok(None);
        }
        self.pair(host).map(Some)
    }

    fn auth(&self, pc_id: &str, key: &[u8]) -> io::Result<bool> {
        let (a, _) = self.call(
            json!({"op": "auth_begin", "pc_id": pc_id}),
            Body::None,
            ANSWER_TIMEOUT,
        )?;
        if a["paired"].as_bool() != Some(true) {
            return Ok(false);
        }
        let nonce = a["nonce"].as_str().unwrap_or_default().to_owned();
        let mac = hex(&hmac(key, format!("mto-auth-pc:{nonce}").as_bytes()));
        let a = match self.call(
            json!({"op": "auth", "mac": mac}),
            Body::None,
            ANSWER_TIMEOUT,
        ) {
            Ok((a, _)) => a,
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Ok(false),
            Err(e) => return Err(e),
        };
        // スマホも同じ鍵を持っているか確かめる。
        let want = hex(&hmac(key, format!("mto-auth-phone:{nonce}").as_bytes()));
        if a["mac"].as_str() != Some(want.as_str()) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                mto_core::msg!("スマホの鍵が合いません", "The phone’s key doesn’t match"),
            ));
        }
        Ok(true)
    }

    fn pair(&self, host: PairHost<'_>) -> io::Result<String> {
        let PairHost {
            pc_id,
            pc_name,
            on_event,
            ..
        } = host;
        // 鍵と数字を作ってスマホに渡す。スマホは入力された数字が合ったときだけ鍵を保存する。
        let begin = || -> io::Result<(String, String)> {
            let key = hex(&random(32)?);
            let code = pairing_code()?;
            let check = hex(&Sha256::digest(format!("mto-pair:{code}:{key}")));
            self.call(
                json!({"op": "pair_begin", "pc_id": pc_id, "pc": pc_name, "key": key, "check": check}),
                Body::None,
                ANSWER_TIMEOUT,
            )?;
            Ok((code, key))
        };
        let (code, mut key) = begin()?;
        let mut go_on = on_event(PairEvent::Code(code));
        let mut wrong = 0;
        while go_on {
            std::thread::sleep(Duration::from_millis(250));
            let (a, _) = self.call(json!({"op": "pair_poll"}), Body::None, STATUS_TIMEOUT)?;
            go_on = match a["state"].as_str().unwrap_or_default() {
                "paired" => return Ok(key),
                "canceled" => {
                    return Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        mto_core::msg!("スマホでキャンセルされました", "Canceled on the phone"),
                    ));
                }
                // 違えすぎた：数字を出し直す。
                "expired" => {
                    let (c, k) = begin()?;
                    key = k;
                    wrong = 0;
                    on_event(PairEvent::Code(c))
                }
                "wrong" => {
                    wrong = a["tries"].as_u64().unwrap_or(wrong);
                    on_event(PairEvent::Wrong(wrong))
                }
                // まだ入力していない。PC の「キャンセル」を見るために知らせる。
                _ => on_event(PairEvent::Wrong(wrong)),
            };
        }
        let _ = self.call(json!({"op": "pair_cancel"}), Body::None, ANSWER_TIMEOUT);
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            mto_core::msg!("ペアにするのをやめました", "Pairing canceled"),
        ))
    }
}

/// スマホが返した失敗を io::Error にする。
fn answer_error(a: &Value) -> io::Error {
    let msg = a["message"].as_str().unwrap_or_default();
    match a["kind"].as_str().unwrap_or_default() {
        "not_found" => io::Error::new(io::ErrorKind::NotFound, msg.to_owned()),
        "needs_consent" => io::Error::new(io::ErrorKind::PermissionDenied, NeedsConsent),
        "denied" => io::Error::new(
            io::ErrorKind::PermissionDenied,
            mto_core::msg!("スマホが断りました: {msg}", "The phone refused: {msg}"),
        ),
        "no_space" => io::Error::new(
            io::ErrorKind::StorageFull,
            mto_core::msg!("スマホの空きが足りません", "Not enough space on the phone"),
        ),
        "bad_request" => io::Error::new(
            io::ErrorKind::InvalidInput,
            mto_core::msg!("要求の形が違います: {msg}", "Malformed request: {msg}"),
        ),
        _ => io::Error::other(mto_core::msg!(
            "スマホで失敗しました: {msg}",
            "Failed on the phone: {msg}"
        )),
    }
}

/// スマホでの確認が必要な失敗。文ではなく型で見分ける（文は言語で変わる）。
#[derive(Debug)]
struct NeedsConsent;

impl std::fmt::Display for NeedsConsent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&mto_core::msg!(
            "ほかの方法で保存したファイルなので、スマホでの確認が必要です",
            "These files were added another way. Confirm on the phone."
        ))
    }
}

impl std::error::Error for NeedsConsent {}

/// `needs_consent` の失敗か（確かめれば進められる）。
pub fn needs_consent(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|x| x.is::<NeedsConsent>())
}

impl DeviceStorage for AoaStorage {
    fn label(&self) -> String {
        format!("{}（AOA）", self.phone_info().model)
    }

    fn leaves_partial_files(&self) -> bool {
        false
    }

    fn free_bytes(&self) -> Option<u64> {
        self.call(json!({"op": "info"}), Body::None, ANSWER_TIMEOUT)
            .ok()
            .and_then(|(a, _)| a["free"].as_u64())
    }

    fn list(&self, dir: &[String]) -> io::Result<Vec<Entry>> {
        let (a, _) = self.call(
            json!({"op": "list", "path": dir}),
            Body::None,
            ANSWER_TIMEOUT,
        )?;
        Ok(a["entries"]
            .as_array()
            .map(|v| {
                v.iter()
                    .map(|e| Entry {
                        name: e["name"].as_str().unwrap_or_default().to_owned(),
                        is_dir: e["dir"].as_bool().unwrap_or(false),
                        size: e["size"].as_u64().unwrap_or(0),
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    fn create_dir_all(&self, dir: &[String]) -> io::Result<()> {
        self.call(
            json!({"op": "mkdir", "path": dir}),
            Body::None,
            ANSWER_TIMEOUT,
        )
        .map(|_| ())
    }

    fn write_file(&self, path: &[String], src: &mut dyn Read, size: u64) -> io::Result<()> {
        // 小さいもの（目印や記録）向け。曲は write_from_file を通る。
        let mut data = Vec::with_capacity(size as usize);
        src.read_to_end(&mut data)?;
        if data.len() as u64 != size {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                mto_core::msg!("大きさが合いません", "Size mismatch"),
            ));
        }
        let sha = hex(&Sha256::digest(&data));
        self.write(path, size, sha, Body::Bytes(&data))
    }

    fn write_from_file_with(
        &self,
        path: &[String],
        src: &Path,
        size: u64,
        _tick: &mut dyn FnMut(u64),
    ) -> io::Result<()> {
        self.write_from_file(path, src, size)
    }

    fn write_from_file(&self, path: &[String], src: &Path, size: u64) -> io::Result<()> {
        // 先に SHA-256 を計算する（スマホは受け取りながら確かめ、合わなければ捨てる）。
        let mut f = std::fs::File::open(src)?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; CHUNK];
        let mut n_total = 0u64;
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            n_total += n as u64;
        }
        if n_total != size {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                mto_core::msg!("大きさが合いません", "Size mismatch"),
            ));
        }
        self.write(path, size, hex(&h.finalize()), Body::File(src))
    }

    fn read_file(&self, path: &[String]) -> io::Result<Vec<u8>> {
        let (a, data) = self.call(
            json!({"op": "read", "path": path}),
            Body::None,
            ANSWER_TIMEOUT,
        )?;
        check_read_size(&a, data.len())?;
        Ok(data)
    }

    fn remove(&self, path: &[String]) -> io::Result<()> {
        self.call(
            json!({"op": "remove", "path": path}),
            Body::None,
            ANSWER_TIMEOUT,
        )
        .map(|_| ())
    }

    fn ask_pending_consent(&self) -> io::Result<Option<(usize, bool)>> {
        self.ask_consent().map(Some)
    }

    fn begin_sync(
        &self,
        pc: &str,
        now: bool,
        on_wait: &mut dyn FnMut(&SyncWait) -> WaitReply,
    ) -> io::Result<bool> {
        if self.protocol() < 3 {
            return Ok(true);
        }
        self.call(
            json!({"op": "hello", "pc": pc, "now": now}),
            Body::None,
            ANSWER_TIMEOUT,
        )?;
        loop {
            let w = match self.poll()? {
                PhoneWait::Go | PhoneWait::Idle => return Ok(true),
                PhoneWait::Waiting(left_ms) => SyncWait::Waiting { left_ms },
                PhoneWait::Skipped => SyncWait::Skipped,
            };
            match on_wait(&w) {
                WaitReply::Keep => {}
                WaitReply::Go => self.decide(true)?,
                WaitReply::Skip => self.decide(false)?,
                WaitReply::GiveUp => return Ok(false),
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    fn report_sync(&self, report: &SyncReport) -> bool {
        // 曲を書いている途中（つながりを使っている）なら知らせない。
        if self.protocol() < 2 || self.link.try_borrow_mut().is_err() {
            return false;
        }
        let mut header = serde_json::to_value(report).unwrap_or(Value::Null);
        header["op"] = json!("status");
        // 知らせられなくても同期は続ける（つながりが切れていれば、次の操作で分かる）。
        match self.call(header, Body::None, STATUS_TIMEOUT) {
            Ok((a, _)) => a["cancel"].as_bool().unwrap_or(false),
            Err(_) => false,
        }
    }
}

impl Drop for AoaStorage {
    fn drop(&mut self) {
        if let Some(link) = self.link.get_mut().as_mut() {
            let _ = link.sender.bye("done");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pnp_serial_is_third_part() {
        assert_eq!(
            pnp_serial(
                r"\\?\usb#vid_0fce&pid_01c0#CB5A1Z2X3Y#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"
            )
            .as_deref(),
            Some("cb5a1z2x3y")
        );
        assert_eq!(pnp_serial(r"\\?\swd#wpdbusenum#_??_usbstor#disk"), None);
    }

    #[test]
    fn hmac_matches_rfc4231() {
        // RFC 4231 test case 2（スマホ側の javax.crypto の HmacSHA256 と同じ答えになること）。
        assert_eq!(
            hex(&hmac(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // 鍵が 64 バイトより長いとき（test case 6）。
        assert_eq!(
            hex(&hmac(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn read_size_is_checked() {
        assert!(check_read_size(&json!({"ok": true, "size": 3}), 3).is_ok());
        assert_eq!(
            check_read_size(&json!({"ok": true, "size": 5}), 3)
                .unwrap_err()
                .kind(),
            io::ErrorKind::UnexpectedEof
        );
        // 古いスマホ側アプリが size を返さなくても、読めたものは使う。
        assert!(check_read_size(&json!({"ok": true}), 3).is_ok());
    }

    #[test]
    fn pairing_code_has_six_digits() {
        for _ in 0..100 {
            let c = pairing_code().unwrap();
            assert_eq!(c.len(), 6);
            assert!(c.bytes().all(|b| b.is_ascii_digit()));
        }
    }

    #[test]
    fn unhex_round_trip() {
        assert_eq!(unhex("00ff10").unwrap(), vec![0, 255, 16]);
        assert!(unhex("0").is_none());
        assert!(unhex("zz").is_none());
    }
}
