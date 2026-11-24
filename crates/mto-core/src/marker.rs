//! 機器の目印（docs/device-registration.md）。
//!
//! 保存領域のいちばん上に `.mto/device.json` を置き、機器ごとの ID を書く。
//! 音楽アプリが中身を拾わないよう、同じフォルダに `.nomedia` も置く。

use crate::storage::DeviceStorage;
use serde::{Deserialize, Serialize};
use std::io;

pub const MARKER_DIR: &str = ".mto";
pub const MARKER_FILE: &str = "device.json";
pub const NOMEDIA_FILE: &str = ".nomedia";

/// `.mto/device.json` の中身。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceMarker {
    /// この保存領域の ID（UUID）。初めて登録したときに作る。
    pub id: String,
    /// 書いたアプリ。
    pub app: String,
    /// ファイル形式の版。
    pub version: u32,
}

impl DeviceMarker {
    pub fn new() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            app: "Music Take-Out".into(),
            version: 1,
        }
    }
}

impl Default for DeviceMarker {
    fn default() -> Self {
        Self::new()
    }
}

fn marker_path() -> Vec<String> {
    vec![MARKER_DIR.into(), MARKER_FILE.into()]
}

/// 目印を読む。なければ None。壊れていれば None として扱う（同期は止めない）。
pub fn read_marker(storage: &dyn DeviceStorage) -> io::Result<Option<DeviceMarker>> {
    match storage.read_file(&marker_path()) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// 目印を書く。`.nomedia` も一緒に置く。
pub fn write_marker(storage: &dyn DeviceStorage, marker: &DeviceMarker) -> io::Result<()> {
    storage.create_dir_all(&[MARKER_DIR.into()])?;
    let nomedia = vec![MARKER_DIR.to_string(), NOMEDIA_FILE.to_string()];
    if !storage.exists(&nomedia)? {
        storage.write_bytes(&nomedia, b"")?;
    }
    let json = serde_json::to_vec_pretty(marker).map_err(io::Error::other)?;
    storage.write_bytes(&marker_path(), &json)
}

/// 目印を読み、なければ作って返す。2つめは新しく作ったかどうか。
pub fn ensure_marker(storage: &dyn DeviceStorage) -> io::Result<(DeviceMarker, bool)> {
    if let Some(m) = read_marker(storage)? {
        return Ok((m, false));
    }
    let m = DeviceMarker::new();
    write_marker(storage, &m)?;
    Ok((m, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::memory::MemoryStorage;

    #[test]
    fn creates_once_then_reads_back() {
        let s = MemoryStorage::new();
        assert_eq!(read_marker(&s).unwrap(), None);
        let (m1, created) = ensure_marker(&s).unwrap();
        assert!(created);
        let (m2, created) = ensure_marker(&s).unwrap();
        assert!(!created);
        assert_eq!(m1, m2);
        let mut files = s.file_paths();
        files.sort();
        assert_eq!(files, [".mto/.nomedia", ".mto/device.json"]);
    }

    #[test]
    fn broken_marker_is_treated_as_missing() {
        let s = MemoryStorage::new();
        s.create_dir_all(&[MARKER_DIR.into()]).unwrap();
        s.write_bytes(&marker_path(), b"{not json").unwrap();
        assert_eq!(read_marker(&s).unwrap(), None);
    }
}
