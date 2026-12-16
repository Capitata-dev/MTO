//! 送り先（機器の保存領域）の一覧と、開き方。
//!
//! 送り先は文字列で表す。
//! - `drive:F:` … ドライブ文字で見える取り外せるドライブ
//! - `mtp:<PnP ID>|<保存領域のオブジェクト ID>` … MTP 機器の保存領域
//! - `phonelink:<フォルダ>` … モバイル連携のスマホ（`C:\Users\<名前>\CrossDevice\Pixel 7a`）
//! - `aoa:<シリアル番号>` … AOA でつなぐスマホ（開くとアクセサリーモードに切り替える）
//! - `test:<フォルダ>` … テスト用の偽の機器（下の「テスト用の機器」）
//!
//! `list_targets` は有線のドライブと MTP だけを返す。モバイル連携と AOA は、開くだけで
//! スマホの状態を変えたり（AOA）、目印が読めなかったり（モバイル連携）するので、`list_routes` で別に返す。

use crate::storage::{DriveStorage, MtpStorage};
use crate::{msc, mtp};
use mto_core::storage::DeviceStorage;
use serde::Serialize;
use std::io;

#[derive(Debug, Clone, Serialize)]
pub struct TargetInfo {
    /// 開くときに渡す文字列。
    pub target: String,
    /// ドライブ文字が変わっても同じになる、見分け用の文字列（ドライブはボリュームシリアル番号）。
    pub stable_id: String,
    /// `drive` か `mtp`。
    pub transport: &'static str,
    /// 機器の名前（MTP なら「Pixel 7a」、ドライブならラベルか `F:`）。
    pub device_name: String,
    /// 保存領域の名前（「内部共有ストレージ」など。ドライブは `F:`）。
    pub storage_name: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

fn win(e: windows::core::Error) -> io::Error {
    io::Error::other(e.to_string())
}

/// 今つながっている送り先を全部返す。開けない MTP 機器（画面ロック中など）は保存領域が 0 個になる。
pub fn list_targets() -> Vec<TargetInfo> {
    if let Some(root) = test_root() {
        return test_targets(&root);
    }
    let mut out = Vec::new();
    for v in msc::list_volumes()
        .into_iter()
        .filter(|v| v.kind == msc::DriveKind::Removable)
    {
        let letter = v.root.trim_end_matches('\\').to_string();
        out.push(TargetInfo {
            target: format!("drive:{letter}"),
            stable_id: format!("volume:{:08X}", v.serial),
            transport: "drive",
            device_name: if v.label.is_empty() {
                letter.clone()
            } else {
                v.label.clone()
            },
            storage_name: letter,
            total_bytes: v.total_bytes,
            free_bytes: v.free_bytes,
        });
    }
    if let Ok(devices) = mtp::list_devices() {
        for d in devices {
            // USB ストレージの機器はドライブ側で扱う。
            if d.pnp_id.to_ascii_lowercase().contains("usbstor") {
                continue;
            }
            let storages = mtp::Device::open(&d.pnp_id)
                .and_then(|dev| dev.storages())
                .unwrap_or_default();
            for s in storages {
                out.push(TargetInfo {
                    target: format!("mtp:{}|{}", d.pnp_id, s.object_id),
                    stable_id: format!("mtp:{}|{}", d.pnp_id, s.object_id),
                    transport: "mtp",
                    device_name: d.friendly_name.clone(),
                    storage_name: s.name.clone(),
                    total_bytes: s.total_bytes,
                    free_bytes: s.free_bytes,
                });
            }
        }
    }
    out
}

/// モバイル連携と AOA の送り先。開かずに分かることだけ。
#[derive(Debug, Clone, Serialize)]
pub struct RouteInfo {
    /// 開くときに渡す文字列（`phonelink:<フォルダ>` か `aoa:<シリアル番号>`）。
    pub target: String,
    /// `phonelink` か `aoa`。
    pub transport: &'static str,
    /// 機種名（モバイル連携はフォルダ名、AOA は USB の製品名。分からなければ空）。
    pub device_name: String,
    /// AOA: すでにアクセサリーモードか。
    pub accessory: bool,
    /// モバイル連携: 設定の `links` のキー（`settings::phone_link_key`）。AOA は None。
    pub link_key: Option<String>,
    /// モバイル連携: 書き込む先（C:）の空き。
    pub free_bytes: Option<u64>,
}

/// モバイル連携と AOA の送り先の一覧。スマホには触れない（AOA に切り替えない）。
pub fn list_routes() -> Vec<RouteInfo> {
    if test_root().is_some() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for r in crate::phonelink::list_roots() {
        out.push(RouteInfo {
            target: format!("phonelink:{}", r.folder.to_string_lossy()),
            transport: "phonelink",
            device_name: r.name.clone(),
            accessory: false,
            link_key: Some(mto_core::settings::phone_link_key(&r.folder)),
            free_bytes: crate::msc::free_bytes(&r.folder.to_string_lossy()),
        });
    }
    for p in crate::aoa::list_phones() {
        out.push(RouteInfo {
            target: format!("aoa:{}", p.serial),
            transport: "aoa",
            device_name: p.product.clone(),
            accessory: p.accessory,
            link_key: None,
            free_bytes: None,
        });
    }
    out
}

/// 送り先を開く。
pub fn open(target: &str) -> io::Result<Box<dyn DeviceStorage>> {
    if let Some(folder) = target.strip_prefix("test:") {
        return open_test(folder);
    }
    if test_root().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "テストのときは本物の機器を開きません",
        ));
    }
    if let Some(folder) = target.strip_prefix("phonelink:") {
        let root = crate::phonelink::list_roots()
            .into_iter()
            .find(|r| r.folder.to_string_lossy().eq_ignore_ascii_case(folder))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    mto_core::msg!("モバイル連携のスマホが見つかりません。スマホ連携で「エクスプローラーにモバイルデバイスを表示」をオンにしてください", "Phone Link phone not found. In Phone Link, turn on “Show mobile device in File Explorer”."),
                )
            })?;
        return Ok(Box::new(crate::phonelink::PhoneLinkStorage::new(root)));
    }
    if let Some(serial) = target.strip_prefix("aoa:") {
        return Ok(Box::new(crate::aoa::connect_paired(serial)?));
    }
    if let Some(letter) = target.strip_prefix("drive:") {
        let vol = msc::volume(letter)
            .filter(|_| letter.len() == 2 && letter.ends_with(':'))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    mto_core::msg!(
                        "ドライブ {letter} が見つかりません",
                        "Drive {letter} not found"
                    ),
                )
            })?;
        if vol.kind != msc::DriveKind::Removable {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                mto_core::msg!(
                    "取り外し可能なドライブにのみ書き込みます",
                    "Only removable drives can be written to"
                ),
            ));
        }
        let label = if vol.label.is_empty() {
            letter.to_string()
        } else {
            format!("{} ({letter})", vol.label)
        };
        return Ok(Box::new(DriveStorage::new(&vol.root, label)));
    }
    if let Some(rest) = target.strip_prefix("mtp:") {
        let (pnp, storage_id) = rest.rsplit_once('|').ok_or(io::ErrorKind::InvalidInput)?;
        let info = mtp::list_devices()
            .map_err(win)?
            .into_iter()
            .find(|d| d.pnp_id == pnp)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    mto_core::msg!(
                        "機器が見つかりません。再接続してください",
                        "Device not found. Reconnect it."
                    ),
                )
            })?;
        let dev = mtp::Device::open(pnp).map_err(win)?;
        let storage = dev
            .storages()
            .map_err(win)?
            .into_iter()
            .find(|s| s.object_id == storage_id)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, mto_core::msg!("保存領域が見えません。画面ロックを解除し、USB を「ファイル転送」にしてください", "Can’t see the storage. Unlock the phone and set USB to “File transfer”.")))?;
        return Ok(Box::new(MtpStorage::new(
            dev,
            &storage,
            &info.friendly_name,
        )));
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        mto_core::msg!(
            "転送先の形式が正しくありません: {target}",
            "Invalid target: {target}"
        ),
    ))
}

// ---- テスト用の機器 ----
//
// 環境変数 `MTO_TEST_DEVICES` にフォルダーを指すと、その中の各フォルダーを取り外せるドライブとして見せる。
// このときは本物の機器（ドライブ・MTP・モバイル連携・AOA）は一つも出さない（テストで本物に書かないため）。
// - 名前が `_` で始まるフォルダーは「外れている」。名前を変えれば、つないだり外したりできる。
// - `<名前>.capacity` というファイル（フォルダーの隣）に容量をバイト数で書くと、空きは「容量 − 中身」になる。
//   なければ 32 GB。

const TEST_CAPACITY: u64 = 32 * 1024 * 1024 * 1024;

/// テスト用の機器を使うか（`MTO_TEST_DEVICES` のフォルダー）。
pub fn test_root() -> Option<std::path::PathBuf> {
    std::env::var_os("MTO_TEST_DEVICES")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
}

fn test_capacity(dir: &std::path::Path) -> u64 {
    let mut f = dir.as_os_str().to_owned();
    f.push(".capacity");
    std::fs::read_to_string(f)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(TEST_CAPACITY)
}

fn test_targets(root: &std::path::Path) -> Vec<TargetInfo> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else {
        return out;
    };
    let mut dirs: Vec<_> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for d in dirs {
        let name = d
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if name.starts_with('_') {
            continue;
        }
        let total = test_capacity(&d);
        let used = crate::storage::dir_size(&d);
        out.push(TargetInfo {
            target: format!("test:{}", d.to_string_lossy()),
            stable_id: format!("test:{name}"),
            transport: "drive",
            device_name: name.clone(),
            storage_name: "TEST".into(),
            total_bytes: total,
            free_bytes: total.saturating_sub(used),
        });
    }
    out
}

fn open_test(folder: &str) -> io::Result<Box<dyn DeviceStorage>> {
    let d = std::path::Path::new(folder);
    let name = d
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    if !d.is_dir() || name.starts_with('_') {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            mto_core::msg!("ドライブ {name} が見つかりません", "Drive {name} not found"),
        ));
    }
    Ok(Box::new(DriveStorage::at_folder(
        d,
        name,
        Some(test_capacity(d)),
    )))
}
