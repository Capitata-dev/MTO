//! ドライブ文字で見える機器（USB ストレージ / SD カード）。

use crate::wstr::{from_wide, to_wide};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::core::PCWSTR;

/// ドライブの種類（GetDriveTypeW の値）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    Removable,
    Fixed,
    Network,
    CdRom,
    Other,
}

#[derive(Debug, Clone)]
pub struct Volume {
    /// 例: `E:\`
    pub root: String,
    pub kind: DriveKind,
    pub label: String,
    /// ボリュームシリアル番号。フォーマットし直すまで変わらない。
    pub serial: u32,
    pub file_system: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

/// 空き容量。`F:\` や `\\?\F:\` の形を受け付ける。
pub fn free_bytes(root: &str) -> Option<u64> {
    let w = to_wide(root);
    let mut free = 0u64;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// 今見えているドライブを全部返す。読めないドライブ（空の CD など）は飛ばす。
pub fn list_volumes() -> Vec<Volume> {
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let w = to_wide(&root);
        let p = PCWSTR(w.as_ptr());
        let kind = match unsafe { GetDriveTypeW(p) } {
            2 => DriveKind::Removable,
            3 => DriveKind::Fixed,
            4 => DriveKind::Network,
            5 => DriveKind::CdRom,
            _ => DriveKind::Other,
        };
        let mut label = [0u16; 261];
        let mut fs = [0u16; 261];
        let mut serial = 0u32;
        let ok = unsafe {
            GetVolumeInformationW(
                p,
                Some(&mut label),
                Some(&mut serial),
                None,
                None,
                Some(&mut fs),
            )
        };
        if ok.is_err() {
            continue;
        }
        let (mut free, mut total) = (0u64, 0u64);
        let _ = unsafe { GetDiskFreeSpaceExW(p, Some(&mut free), Some(&mut total), None) };
        out.push(Volume {
            root,
            kind,
            label: from_wide(&label),
            serial,
            file_system: from_wide(&fs),
            total_bytes: total,
            free_bytes: free,
        });
    }
    out
}
