//! `mto_core::storage::DeviceStorage` の実装。ドライブ（USB ストレージ）と MTP の2つ。

use mto_core::storage::{DeviceStorage, Entry};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

// ---- ドライブ ----

/// 機器へ一度に書く量。
const WRITE_CHUNK: usize = 1 << 20;

/// `src` を読み切って `dst` に書く。読んだ分を `WRITE_CHUNK` までためてから書く。
fn copy_in_chunks(src: &mut impl Read, dst: &mut impl Write) -> io::Result<u64> {
    let mut buf = vec![0u8; WRITE_CHUNK];
    let mut total = 0u64;
    loop {
        let mut filled = 0;
        while filled < buf.len() {
            match src.read(&mut buf[filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        if filled == 0 {
            return Ok(total);
        }
        dst.write_all(&buf[..filled])?;
        total += filled as u64;
    }
}

/// フォルダーの中のファイルの大きさの合計。
pub fn dir_size(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            _ => e.metadata().map(|m| m.len()).unwrap_or(0),
        })
        .sum()
}

/// ドライブ文字で見える保存領域（`F:\` など）。
pub struct DriveStorage {
    /// `\\?\F:\` の形。長いパスでも扱えるようにする。
    root: PathBuf,
    label: String,
    /// テスト用の機器（フォルダー）の容量。あれば空きは「容量 − 中のファイルの合計」で数える。
    capacity: Option<u64>,
}

impl DriveStorage {
    /// `root` は `F:\` や `F:` の形。
    pub fn new(root: &str, label: impl Into<String>) -> Self {
        let letter = root.trim_end_matches(['\\', ':', '/']);
        Self {
            root: PathBuf::from(format!(r"\\?\{letter}:\")),
            label: label.into(),
            capacity: None,
        }
    }

    /// テスト用の機器：ふつうのフォルダーを、取り外せるドライブのように扱う（`targets` の `test:`）。
    pub fn at_folder(root: &Path, label: impl Into<String>, capacity: Option<u64>) -> Self {
        Self {
            root: root.to_path_buf(),
            label: label.into(),
            capacity,
        }
    }

    fn full(&self, p: &[String]) -> PathBuf {
        let mut path = self.root.clone();
        for c in p {
            path.push(c);
        }
        path
    }

    /// 書きかけのファイルにつける名前。書き終えてから本来の名前に変える。
    fn part_name(path: &Path) -> PathBuf {
        let mut s = path.as_os_str().to_owned();
        s.push(".mto-part");
        PathBuf::from(s)
    }
}

impl DeviceStorage for DriveStorage {
    fn label(&self) -> String {
        self.label.clone()
    }

    fn free_bytes(&self) -> Option<u64> {
        if let Some(c) = self.capacity {
            return Some(c.saturating_sub(dir_size(&self.root)));
        }
        crate::msc::free_bytes(&self.root.to_string_lossy())
    }

    fn list(&self, dir: &[String]) -> io::Result<Vec<Entry>> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(self.full(dir))? {
            let e = e?;
            let meta = e.metadata()?;
            out.push(Entry {
                name: e.file_name().to_string_lossy().into_owned(),
                is_dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
            });
        }
        Ok(out)
    }

    fn create_dir_all(&self, dir: &[String]) -> io::Result<()> {
        std::fs::create_dir_all(self.full(dir))
    }

    fn write_file(&self, path: &[String], src: &mut dyn Read, size: u64) -> io::Result<()> {
        let dest = self.full(path);
        let part = Self::part_name(&dest);
        let result = (|| {
            let mut f = std::fs::File::create(&part)?;
            // Windows は USB ストレージをキャッシュなしで書くため、細かく書くと機器との往復が増えて遅い。
            // 1 MB ずつまとめて書く。
            let n = copy_in_chunks(&mut src.take(size), &mut f)?;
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
            f.sync_all()?; // 機器まで書き切るのを待つ
            drop(f);
            std::fs::rename(&part, &dest)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        result
    }

    fn read_file(&self, path: &[String]) -> io::Result<Vec<u8>> {
        std::fs::read(self.full(path))
    }

    fn remove(&self, path: &[String]) -> io::Result<()> {
        let p = self.full(path);
        if std::fs::metadata(&p)?.is_dir() {
            std::fs::remove_dir_all(p)
        } else {
            std::fs::remove_file(p)
        }
    }
}

// ---- MTP ----

/// MTP 機器の保存領域1つ（「内部共有ストレージ」など）。
pub struct MtpStorage {
    device: crate::mtp::Device,
    storage_id: String,
    label: String,
    /// 小文字にしたパス → オブジェクト ID。MTP は名前から ID を探すのが遅いので覚えておく。
    ids: RefCell<HashMap<String, String>>,
}

fn win(e: windows::core::Error) -> io::Error {
    io::Error::other(e.to_string())
}

fn key(p: &[String]) -> String {
    p.iter()
        .map(|s| s.to_lowercase())
        .collect::<Vec<_>>()
        .join("/")
}

impl MtpStorage {
    pub fn new(
        device: crate::mtp::Device,
        storage: &crate::mtp::Storage,
        device_name: &str,
    ) -> Self {
        Self {
            device,
            storage_id: storage.object_id.clone(),
            label: format!("{device_name} / {}", storage.name),
            ids: RefCell::new(HashMap::new()),
        }
    }

    /// パスのオブジェクト ID。なければ None。
    fn resolve(&self, p: &[String]) -> io::Result<Option<String>> {
        if p.is_empty() {
            return Ok(Some(self.storage_id.clone()));
        }
        if let Some(id) = self.ids.borrow().get(&key(p)) {
            return Ok(Some(id.clone()));
        }
        let Some(parent) = self.resolve(&p[..p.len() - 1])? else {
            return Ok(None);
        };
        let name = &p[p.len() - 1];
        // 同じフォルダの子はまとめて覚える（次の曲で探し直さないように）。
        let mut found = None;
        for c in self.device.list_children(&parent).map_err(win)? {
            let mut cp = p[..p.len() - 1].to_vec();
            cp.push(c.name.clone());
            if c.name.eq_ignore_ascii_case(name) {
                found = Some(c.id.clone());
            }
            self.ids.borrow_mut().insert(key(&cp), c.id);
        }
        Ok(found)
    }

    fn forget(&self, p: &[String]) {
        let k = key(p);
        let prefix = format!("{k}/");
        self.ids
            .borrow_mut()
            .retain(|x, _| x != &k && !x.starts_with(&prefix));
    }
}

impl DeviceStorage for MtpStorage {
    fn label(&self) -> String {
        self.label.clone()
    }

    fn leaves_partial_files(&self) -> bool {
        false
    }

    fn free_bytes(&self) -> Option<u64> {
        self.device
            .storages()
            .ok()?
            .into_iter()
            .find(|s| s.object_id == self.storage_id)
            .map(|s| s.free_bytes)
    }

    fn list(&self, dir: &[String]) -> io::Result<Vec<Entry>> {
        let id = self.resolve(dir)?.ok_or(io::ErrorKind::NotFound)?;
        let children = self.device.list_children(&id).map_err(win)?;
        let mut out = Vec::with_capacity(children.len());
        for c in children {
            let mut cp = dir.to_vec();
            cp.push(c.name.clone());
            self.ids.borrow_mut().insert(key(&cp), c.id.clone());
            out.push(Entry {
                name: c.name,
                is_dir: c.is_dir,
                size: c.size,
            });
        }
        Ok(out)
    }

    fn create_dir_all(&self, dir: &[String]) -> io::Result<()> {
        for i in 1..=dir.len() {
            if self.resolve(&dir[..i])?.is_some() {
                continue;
            }
            let parent = self
                .resolve(&dir[..i - 1])?
                .ok_or(io::ErrorKind::NotFound)?;
            let id = self
                .device
                .ensure_folder(&parent, &dir[i - 1])
                .map_err(win)?;
            self.ids.borrow_mut().insert(key(&dir[..i]), id);
        }
        Ok(())
    }

    fn write_file(&self, path: &[String], src: &mut dyn Read, size: u64) -> io::Result<()> {
        let (name, dir) = path.split_last().ok_or(io::ErrorKind::InvalidInput)?;
        let parent = self.resolve(dir)?.ok_or(io::ErrorKind::NotFound)?;
        // MTP は上書きできないので、同じ名前があれば先に消す。
        if let Some(old) = self.resolve(path)? {
            self.device.delete(&old).map_err(win)?;
            self.forget(path);
        }
        let id = self
            .device
            .write_stream(&parent, name, src, size)
            .map_err(win)?;
        self.ids.borrow_mut().insert(key(path), id);
        Ok(())
    }

    fn read_file(&self, path: &[String]) -> io::Result<Vec<u8>> {
        let id = self.resolve(path)?.ok_or(io::ErrorKind::NotFound)?;
        self.device.read_file(&id).map_err(win)
    }

    fn remove(&self, path: &[String]) -> io::Result<()> {
        let id = self.resolve(path)?.ok_or(io::ErrorKind::NotFound)?;
        self.device.delete(&id).map_err(win)?;
        self.forget(path);
        Ok(())
    }

    fn exists(&self, path: &[String]) -> io::Result<bool> {
        Ok(self.resolve(path)?.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 少しずつしか返さない読み元。
    struct Trickle<'a>(&'a [u8]);
    impl Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.0.len().min(buf.len()).min(1000);
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    /// 書いた回数を数える書き先。
    struct Counter(Vec<u8>, usize);
    impl Write for Counter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.1 += 1;
            self.0.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn copies_everything_in_large_writes() {
        let data: Vec<u8> = (0..WRITE_CHUNK * 2 + 123).map(|i| i as u8).collect();
        let mut out = Counter(Vec::new(), 0);
        let n = copy_in_chunks(&mut Trickle(&data), &mut out).unwrap();
        assert_eq!(n, data.len() as u64);
        assert_eq!(out.0, data);
        assert_eq!(out.1, 3); // 1 MB、1 MB、残り
    }

    #[test]
    fn empty_source_writes_nothing() {
        let mut out = Counter(Vec::new(), 0);
        assert_eq!(copy_in_chunks(&mut Trickle(&[]), &mut out).unwrap(), 0);
        assert_eq!(out.1, 0);
    }
}
