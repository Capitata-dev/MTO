//! CD ドライブを Windows の標準の仕組み（DeviceIoControl）で読む。
//!
//! - 目次: IOCTL_CDROM_READ_TOC
//! - 音: IOCTL_CDROM_RAW_READ（CDDA、1セクタ 2352 バイト）
//! - ドライブの名前: IOCTL_STORAGE_QUERY_PROPERTY

use crate::wstr::to_wide;
use mto_core::discid::{PREGAP, SECTOR_BYTES, Toc, TocEntry};
use mto_core::rip::SectorSource;
use serde::Serialize;
use std::ffi::c_void;
use std::io;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW,
    GetLogicalDrives, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::PCWSTR;

// ntddcdrm.h / ntddstor.h の値（CTL_CODE で組み立てたもの）。
const IOCTL_CDROM_READ_TOC: u32 = 0x0002_4000;
const IOCTL_CDROM_RAW_READ: u32 = 0x0002_403E;
const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
const DRIVE_CDROM: u32 = 5;
const TRACK_MODE_CDDA: u32 = 2;
/// RAW_READ の位置は 2048 バイトのセクタで数えたバイト数で渡す。
const COOKED_SECTOR: i64 = 2048;

#[repr(C)]
#[derive(Clone, Copy)]
struct TrackData {
    reserved: u8,
    /// 下位 4 ビットが Control、上位 4 ビットが Adr。
    control_adr: u8,
    number: u8,
    reserved1: u8,
    /// MSF（[1] 分、[2] 秒、[3] フレーム）。
    address: [u8; 4],
}

#[repr(C)]
struct CdromToc {
    length: [u8; 2],
    first: u8,
    last: u8,
    tracks: [TrackData; 100],
}

#[repr(C)]
struct RawReadInfo {
    disk_offset: i64,
    sector_count: u32,
    track_mode: u32,
}

#[repr(C)]
struct StoragePropertyQuery {
    property_id: u32,
    query_type: u32,
    additional: [u8; 4],
}

/// CD ドライブ。
#[derive(Debug, Clone, Serialize)]
pub struct CdDrive {
    /// `A:` の形。
    pub drive: String,
    /// メーカーと型番（分かれば）。
    pub name: String,
}

/// CD ドライブを全部返す（盤が入っていなくても）。
pub fn list_drives() -> Vec<CdDrive> {
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = to_wide(&format!("{letter}:\\"));
        if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_CDROM {
            continue;
        }
        let drive = format!("{letter}:");
        let name = CdReader::open(&drive)
            .ok()
            .and_then(|r| r.product_name())
            .unwrap_or_default();
        out.push(CdDrive { drive, name });
    }
    out
}

/// 開いた CD ドライブ。
pub struct CdReader {
    handle: HANDLE,
}

impl Drop for CdReader {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

impl CdReader {
    /// `A:` や `A` を開く。管理者の権限は要らない。
    pub fn open(drive: &str) -> io::Result<CdReader> {
        let letter = drive
            .trim()
            .chars()
            .next()
            .filter(char::is_ascii_alphabetic)
            .ok_or_else(|| io::Error::other(format!("ドライブ {drive} が分かりません")))?;
        let path = to_wide(&format!(r"\\.\{}:", letter.to_ascii_uppercase()));
        let handle = unsafe {
            CreateFileW(
                PCWSTR(path.as_ptr()),
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .map_err(io::Error::other)?;
        Ok(CdReader { handle })
    }

    fn ioctl(&self, code: u32, input: &[u8], output: &mut [u8]) -> io::Result<u32> {
        let mut returned = 0u32;
        unsafe {
            DeviceIoControl(
                self.handle,
                code,
                (!input.is_empty()).then_some(input.as_ptr() as *const c_void),
                input.len() as u32,
                (!output.is_empty()).then_some(output.as_mut_ptr() as *mut c_void),
                output.len() as u32,
                Some(&mut returned),
                None,
            )
        }
        .map_err(io::Error::other)?;
        Ok(returned)
    }

    /// 目次を読む。盤が入っていない、または音楽 CD でなければエラー。
    pub fn read_toc(&self) -> io::Result<Toc> {
        let mut raw = vec![0u8; std::mem::size_of::<CdromToc>()];
        self.ioctl(IOCTL_CDROM_READ_TOC, &[], &mut raw)
            .map_err(|e| {
                io::Error::other(format!(
                    "CD の目次を読めません（盤が入っていないかもしれません）: {e}"
                ))
            })?;
        // SAFETY: CdromToc は u8 だけでできていて、どのバイト列でも正しい値になる。
        let toc = unsafe { &*(raw.as_ptr() as *const CdromToc) };
        let count = (toc.last as usize).saturating_sub(toc.first as usize) + 1;
        let lba = |t: &TrackData| {
            let [_, m, s, f] = t.address;
            ((m as u32 * 60 + s as u32) * 75 + f as u32).saturating_sub(PREGAP)
        };
        let entries: Vec<TocEntry> = toc.tracks[..count.min(99)]
            .iter()
            .map(|t| TocEntry {
                number: t.number,
                lba: lba(t),
                is_data: t.control_adr & 0x04 != 0,
            })
            .collect();
        let lead_out = lba(&toc.tracks[count.min(99)]);
        Toc::from_entries(&entries, lead_out)
            .ok_or_else(|| io::Error::other("音楽の入っていない CD です"))
    }

    /// ドライブのメーカーと型番。
    pub fn product_name(&self) -> Option<String> {
        let q = StoragePropertyQuery {
            property_id: 0,
            query_type: 0,
            additional: [0; 4],
        };
        // SAFETY: repr(C) の単純な構造体をバイト列として渡す。
        let input = unsafe {
            std::slice::from_raw_parts(
                &q as *const _ as *const u8,
                std::mem::size_of::<StoragePropertyQuery>(),
            )
        };
        let mut out = vec![0u8; 1024];
        let n = self
            .ioctl(IOCTL_STORAGE_QUERY_PROPERTY, input, &mut out)
            .ok()? as usize;
        let field = |at: usize| -> String {
            let off = u32::from_le_bytes(out[at..at + 4].try_into().unwrap()) as usize;
            if off == 0 || off >= n {
                return String::new();
            }
            let end = out[off..n]
                .iter()
                .position(|&b| b == 0)
                .map_or(n, |p| off + p);
            String::from_utf8_lossy(&out[off..end]).trim().to_string()
        };
        // STORAGE_DEVICE_DESCRIPTOR: VendorIdOffset は 12、ProductIdOffset は 16 バイト目。
        let name = format!("{} {}", field(12), field(16)).trim().to_string();
        (!name.is_empty()).then_some(name)
    }
}

impl SectorSource for CdReader {
    fn read_sectors(&mut self, lba: u32, count: u32, buf: &mut [u8]) -> io::Result<()> {
        let info = RawReadInfo {
            disk_offset: lba as i64 * COOKED_SECTOR,
            sector_count: count,
            track_mode: TRACK_MODE_CDDA,
        };
        // SAFETY: repr(C) の単純な構造体をバイト列として渡す。
        let input = unsafe {
            std::slice::from_raw_parts(
                &info as *const _ as *const u8,
                std::mem::size_of::<RawReadInfo>(),
            )
        };
        let want = count as usize * SECTOR_BYTES;
        let got = self.ioctl(IOCTL_CDROM_RAW_READ, input, &mut buf[..want])? as usize;
        if got != want {
            return Err(io::Error::other(format!(
                "{want} バイトのはずが {got} バイトしか読めませんでした"
            )));
        }
        Ok(())
    }
}
