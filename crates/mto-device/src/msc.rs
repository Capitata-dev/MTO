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

/// 最後に読めたドライブの答え。ドライブ文字が残っているのに応えが遅いだけのとき（書き込み中や、
/// 大きな exFAT のカードの空き容量の計算中）は、これを返す。消えたように見せると機器の欄が閉じてしまうため。
/// ドライブ文字が消えたり、読めなくなったりしたら捨てる。
static LAST: Mutex<[Option<Volume>; 26]> = Mutex::new([const { None }; 26]);

/// 今見えているドライブを全部返す。読めないドライブ（空の CD など）は飛ばす。
/// 時間内に応えないドライブは、前に読めた答えがあればそれを返し、なければ飛ばす。
pub fn list_volumes() -> Vec<Volume> {
    let mask = unsafe { GetLogicalDrives() };
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        for (i, v) in last.iter_mut().enumerate() {
            if mask & (1 << i) == 0 {
                *v = None;
            }
        }
    }
    let cached = |slot: usize| LAST.lock().unwrap_or_else(|e| e.into_inner())[slot].clone();
    let mut waits = Vec::new();
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let slot = i as usize;
        let started = Instant::now();
        {
            let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            if p[slot].is_some_and(|t| t.elapsed() >= QUERY_TIMEOUT) {
                // 前の問い合わせが時間切れを過ぎても返っていない。
                drop(p);
                out.extend(cached(slot));
                continue;
            }
            if p[slot].is_none() {
                p[slot] = Some(started);
            }
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let v = query(&root);
            LAST.lock().unwrap_or_else(|e| e.into_inner())[slot] = v.clone();
            let _ = tx.send(v);
            let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            // 自分が始めた印だけを消す（重なった問い合わせが先に終わっても、遅いほうの印は残す）。
            if p[slot] == Some(started) {
                p[slot] = None;
            }
        });
        waits.push((slot, rx));
    }
    let deadline = Instant::now() + QUERY_TIMEOUT;
    for (slot, rx) in waits {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(v) => out.extend(v),
            Err(_) => out.extend(cached(slot)),
        }
    }
    out.sort_by(|a, b| a.root.cmp(&b.root));
    out
}

/// 1台のドライブだけを調べる（`F:` か `F:\`）。開くと決めたドライブ用で、時間切れを設けない。
/// 大きな exFAT のカードは空き容量を答えるのに数秒かかることがあり、一覧の時間切れで「見つかりません」にしないため。
pub fn volume(letter: &str) -> Option<Volume> {
    let root = format!("{}\\", letter.trim_end_matches('\\'));
    query(&root)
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
