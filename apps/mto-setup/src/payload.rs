//! セットアップの exe の後ろにつなげるアプリ一式。
//!
//! ```text
//! [mto-setup の本体][ファイル 1 (brotli)][ファイル 2 (brotli)]…[目録 (JSON)][目録の長さ u64][中身の長さ u64]["MTOSETUP"]
//! ```
//!
//! 目録には、ファイルごとの置き場所・位置・長さと、展開したあとの SHA-256 を持つ。
//! 展開しながら SHA-256 を求め、合わなければ止める。後ろに何もつながっていない exe はアンインストーラー。
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"MTOSETUP";
const TRAILER: u64 = 24;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Index {
    pub version: String,
    pub files: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    /// 入れる先（インストールするフォルダーからの相対、`/` 区切り）。
    pub path: String,
    /// 中身の始まりからの位置。
    pub offset: u64,
    /// 縮めた長さ。
    pub packed: u64,
    /// 展開した長さ。
    pub size: u64,
    pub sha256: String,
}

pub struct Payload {
    exe: PathBuf,
    /// 本体（アンインストーラーとして置く部分）の長さ。
    pub stub_len: u64,
    data_start: u64,
    pub index: Index,
}

/// 展開した中身が目録と合わない。
#[derive(Debug)]
pub struct Broken;

impl std::fmt::Display for Broken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("broken")
    }
}
impl std::error::Error for Broken {}

impl Payload {
    /// 後ろにアプリ一式がつながっていれば読む。
    pub fn open(exe: &Path) -> io::Result<Option<Payload>> {
        let mut f = File::open(exe)?;
        let len = f.metadata()?.len();
        if len < TRAILER {
            return Ok(None);
        }
        f.seek(SeekFrom::End(-(TRAILER as i64)))?;
        let mut t = [0u8; TRAILER as usize];
        f.read_exact(&mut t)?;
        if &t[16..] != MAGIC {
            return Ok(None);
        }
        let index_len = u64::from_le_bytes(t[0..8].try_into().unwrap());
        let data_len = u64::from_le_bytes(t[8..16].try_into().unwrap());
        let Some(stub_len) = len.checked_sub(TRAILER + index_len + data_len) else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, Broken));
        };
        f.seek(SeekFrom::Start(stub_len + data_len))?;
        let mut raw = vec![0u8; index_len as usize];
        f.read_exact(&mut raw)?;
        let index: Index = serde_json::from_slice(&raw)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, Broken))?;
        Ok(Some(Payload {
            exe: exe.to_path_buf(),
            stub_len,
            data_start: stub_len,
            index,
        }))
    }

    /// 1 つのファイルを展開して `out` に書く。`progress` には展開した長さを少しずつ渡す。
    pub fn extract(
        &self,
        entry: &Entry,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64),
    ) -> io::Result<()> {
        let mut f = File::open(&self.exe)?;
        f.seek(SeekFrom::Start(self.data_start + entry.offset))?;
        let mut r = brotli::Decompressor::new(f.take(entry.packed), 1 << 16);
        let mut hash = Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        let mut total = 0u64;
        loop {
            let n = match r.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(io::Error::new(io::ErrorKind::InvalidData, Broken)),
            };
            hash.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            total += n as u64;
            progress(n as u64);
        }
        if total != entry.size || hex(&hash.finalize()) != entry.sha256 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, Broken));
        }
        Ok(())
    }

    /// 全部を展開して確かめる（どこにも書かない）。
    pub fn verify(&self, progress: &mut dyn FnMut(u64)) -> io::Result<()> {
        for e in &self.index.files {
            self.extract(e, &mut io::sink(), progress)?;
        }
        Ok(())
    }

    pub fn total_size(&self) -> u64 {
        self.index.files.iter().map(|e| e.size).sum()
    }
}

/// 本体 `stub` の後ろに `files`（元のファイル、入れる先）をつなげて `out` に書く。
pub fn pack(
    stub: &Path,
    out: &Path,
    version: &str,
    files: &[(PathBuf, String)],
    quality: u32,
) -> io::Result<()> {
    let mut w = io::BufWriter::new(File::create(out)?);
    let mut s = File::open(stub)?;
    if Payload::open(stub)?.is_some() {
        return Err(io::Error::other("the stub already has a payload"));
    }
    io::copy(&mut s, &mut w)?;
    let mut entries = Vec::new();
    let mut offset = 0u64;
    for (src, dest) in files {
        let mut input = File::open(src)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", src.display())))?;
        let mut hash = Sha256::new();
        let mut size = 0u64;
        let mut counter = Counter {
            inner: &mut w,
            n: 0,
        };
        {
            let mut c = brotli::CompressorWriter::new(&mut counter, 1 << 20, quality, 24);
            let mut buf = vec![0u8; 1 << 20];
            loop {
                let n = input.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
                c.write_all(&buf[..n])?;
                size += n as u64;
            }
            c.flush()?;
        }
        let packed = counter.n;
        entries.push(Entry {
            path: dest.clone(),
            offset,
            packed,
            size,
            sha256: hex(&hash.finalize()),
        });
        offset += packed;
    }
    let index = serde_json::to_vec(&Index {
        version: version.into(),
        files: entries,
    })?;
    w.write_all(&index)?;
    w.write_all(&(index.len() as u64).to_le_bytes())?;
    w.write_all(&offset.to_le_bytes())?;
    w.write_all(MAGIC)?;
    w.flush()
}

struct Counter<'a, W: Write> {
    inner: &'a mut W,
    n: u64,
}

impl<W: Write> Write for Counter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.n += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_then_extract() {
        let dir = std::env::temp_dir().join(format!("mto-setup-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stub = dir.join("stub.exe");
        std::fs::write(&stub, b"MZ stub").unwrap();
        let a = dir.join("a.bin");
        std::fs::write(&a, b"hello ".repeat(10000)).unwrap();
        let b = dir.join("b.bin");
        std::fs::write(&b, b"").unwrap();
        let out = dir.join("setup.exe");
        pack(
            &stub,
            &out,
            "1.2.3",
            &[(a.clone(), "a.bin".into()), (b, "sub/b.bin".into())],
            5,
        )
        .unwrap();
        assert!(Payload::open(&stub).unwrap().is_none());
        let p = Payload::open(&out).unwrap().unwrap();
        assert_eq!(p.stub_len, 7);
        assert_eq!(p.index.version, "1.2.3");
        assert_eq!(p.index.files[1].path, "sub/b.bin");
        let mut got = Vec::new();
        let mut seen = 0;
        p.extract(&p.index.files[0], &mut got, &mut |n| seen += n)
            .unwrap();
        assert_eq!(got, std::fs::read(&a).unwrap());
        assert_eq!(seen, 60000);
        p.verify(&mut |_| {}).unwrap();

        // 1 バイトでも変わっていれば止める。
        let mut raw = std::fs::read(&out).unwrap();
        raw[10] ^= 1;
        std::fs::write(&out, &raw).unwrap();
        let p = Payload::open(&out).unwrap().unwrap();
        assert!(p.verify(&mut |_| {}).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
