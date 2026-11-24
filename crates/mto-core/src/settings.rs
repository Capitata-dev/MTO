//! PC 側の設定（`%LOCALAPPDATA%\MusicTakeOut\settings.json`）。
//!
//! 機器ごとの設定は、機器の目印（`.mto/device.json`）の ID で引く。

use crate::format::{Capability, Preset};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

/// 機器の種類（鳴らせる形式の初期値）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeviceKind {
    Android,
    Dap,
    DapDsd,
    Mp3Player,
}

impl DeviceKind {
    pub fn capability(self) -> Capability {
        match self {
            Self::Android => Capability::android(),
            Self::Dap => Capability::dap(),
            Self::DapDsd => Capability::dap_dsd(),
            Self::Mp3Player => Capability::mp3_player(),
        }
    }
}

/// プリセットの保存用の名前。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PresetName {
    Original,
    Flac,
    Mp3,
    Opus,
}

impl PresetName {
    pub fn preset(self) -> Preset {
        match self {
            Self::Original => Preset::Original,
            Self::Flac => Preset::Flac,
            Self::Mp3 => Preset::Mp3,
            Self::Opus => Preset::Opus { kbps: 160 },
        }
    }
}

/// 登録した機器（保存領域）1つの設定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSettings {
    /// 表示する名前（利用者が付ける）。
    pub name: String,
    pub kind: DeviceKind,
    pub preset: PresetName,
    /// 機器の中の音楽フォルダ（`/` 区切り。空ならいちばん上）。
    pub music_dir: String,
    /// WAV の RIFF INFO の文字コード（既定は UTF-8）。
    #[serde(default)]
    pub info_encoding: crate::retag::InfoEncoding,
    /// 最後に同期した日時（UNIX 秒）と結果。
    #[serde(default)]
    pub last_sync: Option<LastSync>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastSync {
    pub at: u64,
    pub copied: usize,
    pub failed: usize,
}

/// PC 側の設定全体。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// 音楽ライブラリのフォルダ。
    #[serde(default)]
    pub library: Option<String>,
    /// FFmpeg の場所。なければ探す。
    #[serde(default)]
    pub ffmpeg: Option<String>,
    /// 機器の ID → 設定。
    #[serde(default)]
    pub devices: BTreeMap<String, DeviceSettings>,
}

impl Settings {
    /// 既定の置き場所。
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
            .unwrap_or_else(std::env::temp_dir);
        base.join("MusicTakeOut").join("settings.json")
    }

    /// 読む。なければ空。壊れていたら空にして、壊れたファイルは `.broken` として残す。
    pub fn load_from(path: &std::path::Path) -> io::Result<Self> {
        match std::fs::read(path) {
            Ok(b) => match serde_json::from_slice(&b) {
                Ok(s) => Ok(s),
                Err(_) => {
                    let _ = std::fs::rename(path, path.with_extension("json.broken"));
                    Ok(Self::default())
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// 書く。書きかけで壊れないよう、別の名前に書いてから置き換える。
    pub fn save_to(&self, path: &std::path::Path) -> io::Result<()> {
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

    #[test]
    fn round_trip_and_broken_file() {
        let dir = std::env::temp_dir().join(format!("mto-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        assert_eq!(Settings::load_from(&path).unwrap(), Settings::default());

        let mut s = Settings {
            library: Some("D:\\Music".into()),
            ..Default::default()
        };
        s.devices.insert(
            "id-1".into(),
            DeviceSettings {
                name: "Pixel".into(),
                kind: DeviceKind::Android,
                preset: PresetName::Original,
                music_dir: "Music".into(),
                info_encoding: Default::default(),
                last_sync: None,
            },
        );
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("\"android\"") && text.contains("\"original\""),
            "{text}"
        );

        std::fs::write(&path, b"{broken").unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), Settings::default());
        assert!(path.with_extension("json.broken").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
