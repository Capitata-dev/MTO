//! Windows のモバイル連携（「エクスプローラーにモバイルデバイスを表示」）で見えるスマホのフォルダ。
//!
//! 仕様は docs/device-connections.md。要点:
//! - Windows に `CrossDevice` の同期ルートとして登録されているフォルダの `storage` の下だけを送り先にする。
//! - 書く・名前を変えるはできるが、直後の数秒は「使用中」などで失敗することがあるので、少し待ってやり直す。
//! - 消すことはできない。消すものはスマホのごみ箱フォルダ（`Recycle bin - Connected device`）へ移す。
//! - スマホにある `.` 始まりのものは見えないので、`.mto` は読まないし書かない。

use crate::wstr::{from_wide, to_wide};
use mto_core::marker::MARKER_DIR;
use mto_core::storage::{DeviceStorage, Entry};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumKeyExW, RegEnumValueW,
    RegOpenKeyExW,
};
use windows::core::{PCWSTR, PWSTR};

/// スマホのごみ箱フォルダの名前（`storage` のすぐ下）。
pub const RECYCLE_BIN: &str = "Recycle bin - Connected device";

const SYNC_ROOTS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";

/// モバイル連携でつながっているスマホ1台。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneLinkRoot {
    /// 機種名（`Pixel 7a`）。Windows が付けたフォルダ名。
    pub name: String,
    /// `C:\Users\<名前>\CrossDevice\Pixel 7a`
    pub folder: PathBuf,
    /// スマホの内部ストレージ（`...\Pixel 7a\storage`）。
    pub storage: PathBuf,
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn open_key(parent: HKEY, sub: &str) -> Option<Key> {
    let w = to_wide(sub);
    let mut k = HKEY::default();
    let r = unsafe { RegOpenKeyExW(parent, PCWSTR(w.as_ptr()), Some(0), KEY_READ, &mut k) };
    (r == ERROR_SUCCESS).then_some(Key(k))
}

fn subkeys(k: &Key) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = [0u16; 512];
    for i in 0.. {
        let mut len = buf.len() as u32;
        let r = unsafe {
            RegEnumKeyExW(
                k.0,
                i,
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if r != ERROR_SUCCESS {
            break;
        }
        out.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    out
}

/// 文字列の値を全部（名前は使わない）。
fn string_values(k: &Key) -> Vec<String> {
    let mut out = Vec::new();
    let mut name = [0u16; 256];
    let mut data = vec![0u8; 4096];
    for i in 0.. {
        let mut name_len = name.len() as u32;
        let mut data_len = data.len() as u32;
        let mut ty = 0u32;
        let r = unsafe {
            RegEnumValueW(
                k.0,
                i,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut ty),
                Some(data.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if r != ERROR_SUCCESS {
            break;
        }
        if ty == REG_SZ.0 {
            let w: Vec<u16> = data[..data_len as usize]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            out.push(from_wide(&w));
        }
    }
    out
}

/// 今の利用者のフォルダの下にあるか（ほかの利用者のスマホは出さない）。
fn in_user_profile(p: &Path) -> bool {
    let Some(home) = std::env::var_os("USERPROFILE") else {
        return false;
    };
    let home = home.to_string_lossy().to_lowercase();
    let p = p.to_string_lossy().to_lowercase();
    p.starts_with(&format!("{}\\", home.trim_end_matches('\\')))
}

/// モバイル連携で見えているスマホを全部返す。
/// Windows に `CrossDevice` の同期ルートとして登録され、`storage` フォルダがあるものだけ。
pub fn list_roots() -> Vec<PhoneLinkRoot> {
    let Some(roots) = open_key(HKEY_LOCAL_MACHINE, SYNC_ROOTS) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for name in subkeys(&roots)
        .into_iter()
        .filter(|n| n.starts_with("CrossDevice!"))
    {
        let Some(users) = open_key(roots.0, &format!(r"{name}\UserSyncRoots")) else {
            continue;
        };
        for folder in string_values(&users).into_iter().map(PathBuf::from) {
            let storage = folder.join("storage");
            if !in_user_profile(&folder) || !storage.is_dir() {
                continue;
            }
            let name = folder
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !out.iter().any(|r: &PhoneLinkRoot| r.folder == folder) {
                out.push(PhoneLinkRoot {
                    name,
                    folder,
                    storage,
                });
            }
        }
    }
    out
}

/// 少し待てば通りそうな失敗か。
/// 書いた直後や名前を変えた直後は、スマホへ送り終わるまで「使用中」や「クラウド操作が失敗しました」になる。
fn transient(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error(),
        // アクセス拒否・共有違反・ロック違反・クラウドファイルの各種エラー（358〜400）
        Some(5 | 32 | 33 | 358..=400)
    )
}

/// 待つ時間（合わせて 12 秒ほど）。
const WAITS_MS: [u64; 7] = [250, 500, 1000, 2000, 2500, 3000, 3000];

fn retry<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    retry_with(&WAITS_MS, &mut op)
}

fn retry_with<T>(waits: &[u64], op: &mut dyn FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut waits = waits.iter();
    loop {
        match op() {
            Err(e) if transient(&e) => match waits.next() {
                Some(ms) => std::thread::sleep(Duration::from_millis(*ms)),
                None => return Err(e),
            },
            r => return r,
        }
    }
}

/// `name` がごみ箱の中でぶつからない名前（`01 曲名 (2).flac`）。
fn free_name(dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !is_dir && !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .expect("番号は尽きない")
}

/// モバイル連携のスマホの内部ストレージ。
pub struct PhoneLinkStorage {
    root: PhoneLinkRoot,
}

impl PhoneLinkStorage {
    pub fn new(root: PhoneLinkRoot) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &PhoneLinkRoot {
        &self.root
    }

    fn full(&self, p: &[String]) -> PathBuf {
        let mut path = self.root.storage.clone();
        for c in p {
            path.push(c);
        }
        path
    }

    /// `.mto` やごみ箱には書かない。
    fn check_writable(p: &[String]) -> io::Result<()> {
        match p.first().map(String::as_str) {
            Some(MARKER_DIR) => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                mto_core::msg!(
                    "モバイル連携では .mto を読み書きしません",
                    "Phone Link doesn’t read or write .mto"
                ),
            )),
            Some(n) if n.eq_ignore_ascii_case(RECYCLE_BIN) => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                mto_core::msg!(
                    "スマホのごみ箱には書きません",
                    "Won’t write to the phone’s trash"
                ),
            )),
            _ => Ok(()),
        }
    }

    fn bin(&self) -> io::Result<PathBuf> {
        let bin = self.root.storage.join(RECYCLE_BIN);
        if bin.is_dir() {
            Ok(bin)
        } else {
            Err(io::Error::new(
                io::ErrorKind::NotFound,
                mto_core::msg!(
                    "スマホのごみ箱フォルダーが見えません",
                    "Can’t see the phone’s trash folder"
                ),
            ))
        }
    }

    /// スマホのごみ箱へ移す。名前がぶつかれば番号を付ける。
    fn move_to_bin(&self, p: &Path) -> io::Result<()> {
        let bin = self.bin()?;
        let name = p
            .file_name()
            .ok_or(io::ErrorKind::InvalidInput)?
            .to_string_lossy()
            .into_owned();
        let is_dir = p.is_dir();
        retry(|| std::fs::rename(p, free_name(&bin, &name, is_dir)))
    }
}

impl DeviceStorage for PhoneLinkStorage {
    fn label(&self) -> String {
        mto_core::msg!("{} / モバイル連携", "{} / Phone Link", self.root.name)
    }

    /// PC 側の控えが C: を使うので、C: の空きを返す（スマホの空きは分からない）。
    fn free_bytes(&self) -> Option<u64> {
        let s = self.root.storage.to_string_lossy();
        let drive = s.get(..3)?;
        crate::msc::free_bytes(drive)
    }

    fn list(&self, dir: &[String]) -> io::Result<Vec<Entry>> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(self.full(dir))? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            if dir.is_empty() && name.eq_ignore_ascii_case(RECYCLE_BIN) {
                continue;
            }
            // 中身を取りに行かないよう、ファイルの属性だけを見る。
            let meta = e.metadata()?;
            out.push(Entry {
                name,
                is_dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
            });
        }
        Ok(out)
    }

    fn create_dir_all(&self, dir: &[String]) -> io::Result<()> {
        Self::check_writable(dir)?;
        let p = self.full(dir);
        retry(|| std::fs::create_dir_all(&p))
    }

    fn write_file(&self, path: &[String], src: &mut dyn Read, size: u64) -> io::Result<()> {
        Self::check_writable(path)?;
        let dest = self.full(path);
        let mut part = dest.as_os_str().to_owned();
        part.push(".mto-part");
        let part = PathBuf::from(part);
        let mut f = retry(|| std::fs::File::create(&part))?;
        let n = io::copy(&mut src.take(size), &mut f)?;
        if n != size {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                mto_core::msg!(
                    "読み元が予告した大きさより短い",
                    "Source was shorter than announced"
                ),
            ));
        }
        f.flush()?;
        drop(f);
        // 前のファイルは上書きせず（消せないので）、ごみ箱へ移してから置く。
        if dest.exists() {
            self.move_to_bin(&dest)?;
        }
        retry(|| std::fs::rename(&part, &dest))
    }

    fn read_file(&self, path: &[String]) -> io::Result<Vec<u8>> {
        if path.first().map(String::as_str) == Some(MARKER_DIR) {
            return Err(io::ErrorKind::NotFound.into());
        }
        let p = self.full(path);
        retry(|| std::fs::read(&p))
    }

    /// 消さずに、スマホのごみ箱へ移す（30 日でスマホが消す）。
    fn remove(&self, path: &[String]) -> io::Result<()> {
        Self::check_writable(path)?;
        if path.is_empty() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let p = self.full(path);
        std::fs::symlink_metadata(&p)?;
        self.move_to_bin(&p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mto-pl-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("storage").join(RECYCLE_BIN)).unwrap();
        d
    }

    fn storage(d: &Path) -> PhoneLinkStorage {
        PhoneLinkStorage::new(PhoneLinkRoot {
            name: "Phone".into(),
            folder: d.to_path_buf(),
            storage: d.join("storage"),
        })
    }

    fn p(s: &str) -> Vec<String> {
        mto_core::storage::split_path(s)
    }

    #[test]
    fn removed_files_go_to_the_bin_with_numbers() {
        let d = tmp("bin");
        let s = storage(&d);
        s.create_dir_all(&p("Music/A")).unwrap();
        for _ in 0..2 {
            s.write_bytes(&p("Music/A/01 x.flac"), b"abc").unwrap();
            s.remove(&p("Music/A/01 x.flac")).unwrap();
        }
        let bin = d.join("storage").join(RECYCLE_BIN);
        assert!(bin.join("01 x.flac").is_file());
        assert!(bin.join("01 x (2).flac").is_file());
        assert!(!s.exists(&p("Music/A/01 x.flac")).unwrap());
        // ごみ箱は一覧に出さない。
        assert!(s.list(&[]).unwrap().iter().all(|e| e.name != RECYCLE_BIN));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn overwriting_moves_the_old_file_to_the_bin() {
        let d = tmp("over");
        let s = storage(&d);
        s.create_dir_all(&p("Music")).unwrap();
        s.write_bytes(&p("Music/a.mp3"), b"old").unwrap();
        s.write_bytes(&p("Music/a.mp3"), b"new").unwrap();
        assert_eq!(s.read_file(&p("Music/a.mp3")).unwrap(), b"new");
        assert_eq!(
            std::fs::read(d.join("storage").join(RECYCLE_BIN).join("a.mp3")).unwrap(),
            b"old"
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn marker_folder_is_never_touched() {
        let d = tmp("marker");
        let s = storage(&d);
        assert!(s.create_dir_all(&p(".mto")).is_err());
        assert!(s.write_bytes(&p(".mto/device.json"), b"{}").is_err());
        assert_eq!(
            s.read_file(&p(".mto/manifest.json")).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert!(!d.join("storage").join(".mto").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn retries_only_transient_errors() {
        let mut n = 0;
        let r = retry_with(&[1, 1, 1], &mut || {
            n += 1;
            if n < 3 {
                Err(io::Error::from_raw_os_error(32))
            } else {
                Ok(n)
            }
        });
        assert_eq!(r.unwrap(), 3);
        let mut n = 0;
        let r: io::Result<()> = retry_with(&[1, 1, 1], &mut || {
            n += 1;
            Err(io::ErrorKind::NotFound.into())
        });
        assert!(r.is_err());
        assert_eq!(n, 1, "見つからないときはやり直さない");
    }
}
