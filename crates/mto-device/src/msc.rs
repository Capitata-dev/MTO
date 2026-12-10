//! ドライブ文字で見える機器（USB ストレージ / SD カード）。

use crate::wstr::{from_wide, to_wide};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};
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

/// 1台のドライブに答えを待つ長さ。メディアの入っていない読み取り装置などは、
/// 問い合わせに何十秒も応えないことがあるため、これを過ぎたら飛ばす。
const QUERY_TIMEOUT: Duration = Duration::from_millis(1500);

/// 問い合わせ中のドライブ文字と、問い合わせを始めた時刻。応えないドライブに、続けて問い合わせを重ねないために使う。
/// 飛ばすのは時間切れを過ぎても応えないドライブだけ。たまたま別の問い合わせと重なっただけのドライブは、
/// 飛ばすと「見つかりません」になる（登録の途中で 5 秒ごとの見回りと重なったときなど）ので、もう一度問い合わせる。
static PENDING: Mutex<[Option<Instant>; 26]> = Mutex::new([None; 26]);

/// 今見えているドライブを全部返す。読めないドライブ（空の CD など）と、
/// 時間内に応えないドライブは飛ばす。
pub fn list_volumes() -> Vec<Volume> {
    let mask = unsafe { GetLogicalDrives() };
    let mut waits = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let slot = i as usize;
        let started = Instant::now();
        {
            let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            if p[slot].is_some_and(|t| t.elapsed() >= QUERY_TIMEOUT) {
                continue; // 前の問い合わせが時間切れを過ぎても返っていない。
            }
            if p[slot].is_none() {
                p[slot] = Some(started);
            }
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(query(&root));
            let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            // 自分が始めた印だけを消す（重なった問い合わせが先に終わっても、遅いほうの印は残す）。
            if p[slot] == Some(started) {
                p[slot] = None;
            }
        });
        waits.push(rx);
    }
    let deadline = Instant::now() + QUERY_TIMEOUT;
    waits
        .into_iter()
        .filter_map(|rx| {
            let left = deadline.saturating_duration_since(Instant::now());
            rx.recv_timeout(left).ok().flatten()
        })
        .collect()
}

fn query(root: &str) -> Option<Volume> {
    let w = to_wide(root);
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
    unsafe {
        GetVolumeInformationW(
            p,
            Some(&mut label),
            Some(&mut serial),
            None,
            None,
            Some(&mut fs),
        )
    }
    .ok()?;
    let (mut free, mut total) = (0u64, 0u64);
    let _ = unsafe { GetDiskFreeSpaceExW(p, Some(&mut free), Some(&mut total), None) };
    Some(Volume {
        root: root.to_string(),
        kind,
        label: from_wide(&label),
        serial,
        file_system: from_wide(&fs),
        total_bytes: total,
        free_bytes: free,
    })
}
