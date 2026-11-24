//! 送り先（機器の保存領域）の一覧と、開き方。
//!
//! 送り先は文字列で表す。
//! - `drive:F:` … ドライブ文字で見える取り外せるドライブ
//! - `mtp:<PnP ID>|<保存領域のオブジェクト ID>` … MTP 機器の保存領域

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

/// 送り先を開く。
pub fn open(target: &str) -> io::Result<Box<dyn DeviceStorage>> {
    if let Some(letter) = target.strip_prefix("drive:") {
        let vol = msc::list_volumes()
            .into_iter()
            .find(|v| v.root.trim_end_matches('\\').eq_ignore_ascii_case(letter))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("ドライブ {letter} が見つかりません"),
                )
            })?;
        if vol.kind != msc::DriveKind::Removable {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "取り外せるドライブにだけ書きます",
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
                    "機器が見つかりません。つなぎ直してください",
                )
            })?;
        let dev = mtp::Device::open(pnp).map_err(win)?;
        let storage = dev
            .storages()
            .map_err(win)?
            .into_iter()
            .find(|s| s.object_id == storage_id)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "保存領域が見えません。画面ロックを解除し、USB を「ファイル転送」にしてください"))?;
        return Ok(Box::new(MtpStorage::new(
            dev,
            &storage,
            &info.friendly_name,
        )));
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("送り先の形が違います: {target}"),
    ))
}
