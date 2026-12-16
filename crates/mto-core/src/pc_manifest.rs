//! PC 側に持つ、機器ごとの同期の記録（manifest）の控え。
//!
//! モバイル連携ではスマホの `.mto/manifest.json` が読めないので（docs/device-connections.md）、
//! 無線で同期するときはこの控えを使う。
//!
//! - `base`: 最後に有線で機器と合わせたときの記録。
//! - `current`: そのあと無線で足したり置き換えたりした分を含めた、今の記録。
//!
//! 次に有線でつないだとき、`base` → `current` の差分だけを機器の記録に当ててから書き込む。
//! 差分だけにするのは、そのあいだに別の PC が有線で同期していても、その分を消さないため。

use crate::sync::Manifest;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcManifest {
    pub base: Manifest,
    pub current: Manifest,
}

impl PcManifest {
    /// 機器 ID ごとの置き場所（設定ファイルと同じフォルダの `manifests` の下）。
    pub fn path_for(device_id: &str) -> PathBuf {
        let dir = crate::settings::Settings::default_path()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(std::env::temp_dir);
        // ID は UUID だが、念のためファイル名に使えない文字は除く。
        let safe: String = device_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        dir.join("manifests").join(format!("{safe}.json"))
    }

    /// 有線で機器と合わせた直後の控え（差分なし）。
    pub fn wired(m: &Manifest) -> Self {
        Self {
            base: m.clone(),
            current: m.clone(),
        }
    }

    /// 無線で同期した分が、まだ機器に書かれていないか。
    pub fn has_pending(&self) -> bool {
        self.base.files != self.current.files
    }

    /// 機器から読んだ記録に、無線で変えた分（`base` → `current` の差分）を当てる。
    pub fn apply_to(&self, device: &Manifest) -> Manifest {
        let mut m = device.clone();
        for (k, e) in &self.current.files {
            if self.base.files.get(k) != Some(e) {
                m.files.insert(k.clone(), e.clone());
            }
        }
        for k in self.base.files.keys() {
            if !self.current.files.contains_key(k) {
                m.files.remove(k);
            }
        }
        m
    }

    /// 読む。なければ None。
    pub fn load(path: &Path) -> io::Result<Option<Self>> {
        match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b)
                .map(Some)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// 書く。書きかけで壊れないよう、別の名前に書いてから置き換える。
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(self).map_err(io::Error::other)?,
        )?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::ManifestEntry;

    fn entry(path: &str, size: u64) -> (String, ManifestEntry) {
        (
            path.to_lowercase(),
            ManifestEntry {
                path: path.into(),
                source: path.into(),
                source_size: size,
                source_mtime: 0,
                size,
                variant: "copy".into(),
                adopted: false,
            },
        )
    }

    fn manifest(es: &[(&str, u64)]) -> Manifest {
        Manifest {
            version: 1,
            files: es.iter().map(|(p, s)| entry(p, *s)).collect(),
        }
    }

    #[test]
    fn only_the_wireless_changes_are_applied() {
        let base = manifest(&[("Music/a", 1), ("Music/b", 1), ("Music/c", 1)]);
        let mut pc = PcManifest::wired(&base);
        assert!(!pc.has_pending());
        // 無線で: d を足し、b を送り直し、c を置き換えて消した。
        pc.current = manifest(&[("Music/a", 1), ("Music/b", 2), ("Music/d", 1)]);
        assert!(pc.has_pending());
        // そのあいだに別の PC が有線で e を足していた。
        let device = manifest(&[
            ("Music/a", 1),
            ("Music/b", 1),
            ("Music/c", 1),
            ("Music/e", 1),
        ]);
        let merged = pc.apply_to(&device);
        assert_eq!(
            merged,
            manifest(&[
                ("Music/a", 1),
                ("Music/b", 2),
                ("Music/d", 1),
                ("Music/e", 1)
            ])
        );
    }

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("mto-pcm-{}", std::process::id()));
        let path = dir.join("x.json");
        assert_eq!(PcManifest::load(&path).unwrap(), None);
        let pc = PcManifest::wired(&manifest(&[("Music/a", 1)]));
        pc.save(&path).unwrap();
        assert_eq!(PcManifest::load(&path).unwrap(), Some(pc));
        let _ = std::fs::remove_dir_all(dir);
    }
}
