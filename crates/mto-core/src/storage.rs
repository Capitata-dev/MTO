//! 機器の保存領域を、つながり方（USB ストレージ / MTP）に関係なく同じ操作で扱うための約束事。
//!
//! パスは保存領域のいちばん上からの名前の並び（`["Music", "A", "B", "01 C.flac"]`）で表す。

use std::io::{self, Read};

/// 読んだ量を数えて知らせる読み元。
struct Counting<'a, R> {
    inner: R,
    done: u64,
    tick: &'a mut dyn FnMut(u64),
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.done += n as u64;
            (self.tick)(self.done);
        }
        Ok(n)
    }
}

/// フォルダの中の1項目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

/// 機器の保存領域1つ（スマホの内部ストレージ、SD カード、DAP のドライブなど）。
/// 同期の前に、機器の側で待っている様子。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SyncWait {
    /// 数えている（残りのミリ秒）。
    Waiting { left_ms: u64 },
    /// 「今回は同期しない」が選ばれた（「今すぐ同期」かケーブルを抜くまで）。
    Skipped,
}

/// 待っているあいだの PC の側の答え。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitReply {
    /// そのまま待つ。
    Keep,
    /// PC の「今すぐ同期」。
    Go,
    /// PC の「今回は同期しない」。
    Skip,
    /// 待つのをやめる（同期しない）。
    GiveUp,
}

pub trait DeviceStorage {
    /// 表示用の名前（「Pixel 7a / 内部共有ストレージ」など）。
    fn label(&self) -> String;

    /// 空き容量（バイト）。分からなければ None。
    fn free_bytes(&self) -> Option<u64>;

    /// フォルダの中身。フォルダがなければ `NotFound`。
    fn list(&self, dir: &[String]) -> io::Result<Vec<Entry>>;

    /// フォルダを作る。途中のフォルダも作る。すでにあれば何もしない。
    fn create_dir_all(&self, dir: &[String]) -> io::Result<()>;

    /// ファイルを書く。同じ名前のファイルがあれば置き換える。
    /// `size` は書くバイト数（MTP は先に知らせる必要がある）。
    fn write_file(&self, path: &[String], src: &mut dyn Read, size: u64) -> io::Result<()>;

    /// ファイルを全部読む。
    fn read_file(&self, path: &[String]) -> io::Result<Vec<u8>>;

    /// ファイルかフォルダを消す。フォルダは中身ごと消す。なければ `NotFound`。
    fn remove(&self, path: &[String]) -> io::Result<()>;

    /// ファイルかフォルダがあるか。
    fn exists(&self, path: &[String]) -> io::Result<bool> {
        let Some((name, dir)) = path.split_last() else {
            return Ok(true);
        };
        match self.list(dir) {
            Ok(entries) => Ok(entries.iter().any(|e| e.name.eq_ignore_ascii_case(name))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// PC のファイルを書く。中身を先に確かめたい経路（AOA は書く前に SHA-256 を送る）は、これを上書きする。
    fn write_from_file(&self, path: &[String], src: &std::path::Path, size: u64) -> io::Result<()> {
        let mut f = std::fs::File::open(src)?;
        self.write_file(path, &mut f, size)
    }

    /// `write_from_file` と同じだが、読み進めた量（そのファイルの頭からのバイト数）を `tick` で知らせる。
    /// 進み具合の表示のため。`write_from_file` を上書きした経路は、これも上書きして知らせなしで書く。
    fn write_from_file_with(
        &self,
        path: &[String],
        src: &std::path::Path,
        size: u64,
        tick: &mut dyn FnMut(u64),
    ) -> io::Result<()> {
        let f = std::fs::File::open(src)?;
        let mut r = Counting {
            inner: f,
            done: 0,
            tick,
        };
        self.write_file(path, &mut r, size)
    }

    /// 書きかけのファイル（`<名前>.mto-part`）を作る経路か。作る経路では、同期の初めに、
    /// 前に途中で切れて残ったものを片付ける。フォルダの一覧が遅い経路（MTP など）は false にする。
    fn leaves_partial_files(&self) -> bool {
        true
    }

    /// 利用者の確認が要るため止めた操作（AOA では、ほかの経路で入れたファイルの置き換えや削除）を、
    /// まとめて 1 回確かめてもらう。返り値は（確かめた数, 許可されたか）。確かめる仕組みがない経路は None。
    fn ask_pending_consent(&self) -> io::Result<Option<(usize, bool)>> {
        Ok(None)
    }

    /// 同期を始めてよいかを機器に聞く。AOA では、スマホの画面に「{n}秒後に同期」と
    /// 「今回は同期しない」を出し、決まるまで待つ。`pc` は PC の名前。
    /// 待っているあいだ `on_wait` を何度も呼ぶ（PC の画面に出し、PC の側のボタンを伝えるため）。
    /// 返り値は、同期を始めるか（false なら `on_wait` が [`WaitReply::GiveUp`] を返した）。
    /// `now` は、利用者が PC で同期を押したとき：数えずにすぐ始める（「今回は同期しない」のあとでも）。
    fn begin_sync(
        &self,
        _pc: &str,
        _now: bool,
        _on_wait: &mut dyn FnMut(&SyncWait) -> WaitReply,
    ) -> io::Result<bool> {
        Ok(true)
    }

    /// 同期の進み具合を機器に知らせる（AOA ではスマホの画面と通知に出す）。
    /// 返り値は、機器の側で中止が押されたか。知らせる仕組みがない経路は何もしない。
    fn report_sync(&self, _report: &SyncReport) -> bool {
        false
    }

    /// バイト列をそのまま書く。
    fn write_bytes(&self, path: &[String], data: &[u8]) -> io::Result<()> {
        self.write_file(path, &mut &data[..], data.len() as u64)
    }
}

/// 機器に知らせる同期の進み具合（`DeviceStorage::report_sync`）。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SyncReport {
    Syncing {
        /// 送り終えた曲の数と、送る曲の数。
        done: usize,
        total: usize,
        /// 残りの見込み（秒）。まだ分からなければ None。
        left_secs: Option<u64>,
        albums: Vec<AlbumReport>,
    },
    Done {
        added: usize,
        removed: usize,
        bytes: u64,
        albums: Vec<AlbumReport>,
    },
    Canceled {
        done: usize,
        total: usize,
    },
}

/// 送るアルバム 1 枚の進み具合。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct AlbumReport {
    pub title: String,
    pub artist: String,
    /// 送る曲の数と、そのうち送り終えた数。
    pub songs: usize,
    pub sent: usize,
}

/// `"Music/A/B"` のような文字列を名前の並びにする。
pub fn split_path(p: &str) -> Vec<String> {
    p.split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// テスト用の、メモリの中だけにある保存領域。
pub mod memory {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// キーは小文字にしたパス（FAT / MTP と同じく大文字小文字を区別しない）。値は (表示名のパス, 中身)。
    type Files = BTreeMap<String, (Vec<String>, Vec<u8>)>;

    #[derive(Default)]
    pub struct MemoryStorage {
        files: RefCell<Files>,
        dirs: RefCell<BTreeMap<String, Vec<String>>>,
    }

    fn key(p: &[String]) -> String {
        p.iter()
            .map(|s| s.to_lowercase())
            .collect::<Vec<_>>()
            .join("/")
    }

    impl MemoryStorage {
        pub fn new() -> Self {
            Self::default()
        }

        /// 中身のあるファイルのパスを全部返す（確認用）。
        pub fn file_paths(&self) -> Vec<String> {
            self.files
                .borrow()
                .values()
                .map(|(p, _)| p.join("/"))
                .collect()
        }
    }

    impl DeviceStorage for MemoryStorage {
        fn label(&self) -> String {
            "memory".into()
        }

        fn free_bytes(&self) -> Option<u64> {
            None
        }

        fn list(&self, dir: &[String]) -> io::Result<Vec<Entry>> {
            if !dir.is_empty() && !self.dirs.borrow().contains_key(&key(dir)) {
                return Err(io::ErrorKind::NotFound.into());
            }
            let depth = dir.len();
            let prefix = key(dir);
            let under = |k: &str| depth == 0 || k.starts_with(&format!("{prefix}/"));
            let mut out = Vec::new();
            for (k, p) in self.dirs.borrow().iter() {
                if p.len() == depth + 1 && under(k) {
                    out.push(Entry {
                        name: p[depth].clone(),
                        is_dir: true,
                        size: 0,
                    });
                }
            }
            for (k, (p, data)) in self.files.borrow().iter() {
                if p.len() == depth + 1 && under(k) {
                    out.push(Entry {
                        name: p[depth].clone(),
                        is_dir: false,
                        size: data.len() as u64,
                    });
                }
            }
            Ok(out)
        }

        fn create_dir_all(&self, dir: &[String]) -> io::Result<()> {
            for i in 1..=dir.len() {
                let k = key(&dir[..i]);
                if self.files.borrow().contains_key(&k) {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        crate::msg!(
                            "同じ名前のファイルがあります",
                            "A file with the same name exists"
                        ),
                    ));
                }
                self.dirs
                    .borrow_mut()
                    .entry(k)
                    .or_insert_with(|| dir[..i].to_vec());
            }
            Ok(())
        }

        fn write_file(&self, path: &[String], src: &mut dyn Read, size: u64) -> io::Result<()> {
            let (_, dir) = path.split_last().ok_or(io::ErrorKind::InvalidInput)?;
            if !dir.is_empty() && !self.dirs.borrow().contains_key(&key(dir)) {
                return Err(io::ErrorKind::NotFound.into());
            }
            let mut data = Vec::with_capacity(size as usize);
            src.read_to_end(&mut data)?;
            if data.len() as u64 != size {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    crate::msg!("大きさが合いません", "Size mismatch"),
                ));
            }
            self.files
                .borrow_mut()
                .insert(key(path), (path.to_vec(), data));
            Ok(())
        }

        fn read_file(&self, path: &[String]) -> io::Result<Vec<u8>> {
            self.files
                .borrow()
                .get(&key(path))
                .map(|(_, d)| d.clone())
                .ok_or_else(|| io::ErrorKind::NotFound.into())
        }

        fn remove(&self, path: &[String]) -> io::Result<()> {
            let k = key(path);
            if self.files.borrow_mut().remove(&k).is_some() {
                return Ok(());
            }
            if self.dirs.borrow_mut().remove(&k).is_none() {
                return Err(io::ErrorKind::NotFound.into());
            }
            let prefix = format!("{k}/");
            self.dirs
                .borrow_mut()
                .retain(|d, _| !d.starts_with(&prefix));
            self.files
                .borrow_mut()
                .retain(|f, _| !f.starts_with(&prefix));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::memory::MemoryStorage;
    use super::*;

    #[test]
    fn memory_storage_basics() {
        let s = MemoryStorage::new();
        let p = split_path("Music/A/01 x.flac");
        assert!(
            s.write_bytes(&p, b"abc").is_err(),
            "フォルダがないと書けない"
        );
        s.create_dir_all(&p[..2]).unwrap();
        s.write_bytes(&p, b"abc").unwrap();
        assert!(s.exists(&p).unwrap());
        assert!(
            s.exists(&split_path("music/a/01 X.FLAC")).unwrap(),
            "大文字小文字は区別しない"
        );
        assert_eq!(s.read_file(&p).unwrap(), b"abc");
        assert_eq!(
            s.list(&split_path("Music")).unwrap(),
            vec![Entry {
                name: "A".into(),
                is_dir: true,
                size: 0
            }]
        );
        s.remove(&split_path("Music")).unwrap();
        assert!(!s.exists(&p).unwrap());
        assert!(s.file_paths().is_empty());
    }
}
