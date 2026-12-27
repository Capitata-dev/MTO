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

/// 機器をつないだときの動き。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OnConnect {
    /// 何もしない。
    Nothing,
    /// 同期の内容を通知で見せる（同期は始めない）。
    #[default]
    Show,
    /// そのまま同期を始める。
    Auto,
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
    /// アップサンプリングの上限のサンプルレート（例: 192000）。None なら上げない。
    /// 可逆の曲を FLAC で送るときだけ使う（`format::decide_full`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upsample: Option<u32>,
    /// 機器に入れるプレイリストの id（`playlist::PlaylistStore`）。選んだプレイリストの曲も同期の範囲に入る。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub playlists: Vec<String>,
    /// アルバムとは別に1曲ずつ入れた曲（ライブラリからの相対パス、`/` 区切り）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub songs: Vec<String>,
    /// 機器の中でのフォルダーの分け方（既定はアーティスト › アルバム › 曲）。
    #[serde(default)]
    pub layout: crate::layout::FolderLayout,
    /// 入れる範囲（既定はライブラリ全部）。
    #[serde(default)]
    pub scope: Scope,
    /// つないだときの動き（既定は同期の内容を見せる）。
    #[serde(default)]
    pub on_connect: OnConnect,
    /// 最後に同期した日時（UNIX 秒）と結果。
    #[serde(default)]
    pub last_sync: Option<LastSync>,
    /// 最後につないだときに見えた様子。つないでいないときの表示に使う。
    #[serde(default)]
    pub last_seen: Option<SeenInfo>,
    /// この機器に入れる音楽の上限（バイト）。MTO が入れた曲の合計がこれを超える同期はしない。None なら上限なし。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastSync {
    pub at: u64,
    pub copied: usize,
    pub failed: usize,
}

/// 最後につないだときの様子。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenInfo {
    /// `drive` か `mtp`。
    pub transport: String,
    pub storage_name: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    /// 機器に入っている、MTO が入れた曲の数と大きさ。
    #[serde(default)]
    pub mto_tracks: usize,
    #[serde(default)]
    pub mto_bytes: u64,
    /// 最後につないだ時刻（UNIX 秒）。
    #[serde(default)]
    pub at: u64,
    /// 最後に見たとき機器に入っていたアルバムの鍵（MTO が入れたもの）。つないでいないときの表示用。
    #[serde(default)]
    pub synced_albums: Vec<String>,
}

/// 入れる範囲。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Scope {
    /// ライブラリ全部。
    #[default]
    All,
    /// 選んだアルバム（`library::album_key` の値）だけ。
    Albums { albums: Vec<String> },
}

impl Scope {
    pub fn includes(&self, album_key: &str) -> bool {
        match self {
            Self::All => true,
            Self::Albums { albums } => albums.iter().any(|a| a == album_key),
        }
    }

    /// アルバムを範囲に入れる／外す。「全部」のときに外すと、ほかを全部入れた「選んだアルバム」になる。
    pub fn set(&mut self, album_key: &str, include: bool, all_keys: &[String]) {
        let mut list = match self {
            Self::All => all_keys.to_vec(),
            Self::Albums { albums } => std::mem::take(albums),
        };
        list.retain(|k| k != album_key);
        if include {
            list.push(album_key.to_string());
        }
        list.sort();
        *self = Self::Albums { albums: list };
    }
}

/// PC 側の設定全体。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// 音楽ライブラリのフォルダ。
    #[serde(default)]
    pub library: Option<String>,
    /// 追加したライブラリのフォルダー（`library` のほか）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub library_extra: Vec<String>,
    /// FFmpeg の場所。なければ探す。
    #[serde(default)]
    pub ffmpeg: Option<String>,
    /// 機器の ID → 設定。
    #[serde(default)]
    pub devices: BTreeMap<String, DeviceSettings>,
    /// 「今後聞かない」にした機器（`TargetInfo::stable_id`）。
    #[serde(default)]
    pub ignored: Vec<String>,
    /// 「今後聞かない」にした機器の名前（設定の画面で見分けるため）。
    #[serde(default)]
    pub ignored_names: BTreeMap<String, String>,
    /// 目印（`.mto`）が読めない経路 → 機器の ID。今はモバイル連携だけ（`phone_link_key`）。
    /// docs/device-connections.md: 経路を覚えておき、どの経路で現れても同じ機器として扱う。
    #[serde(default)]
    pub links: BTreeMap<String, String>,
    /// MTO Link が入っていると分かったスマホの USB のシリアル番号。「充電のみ」でつながったら、
    /// 自分で AOA に切り替えてつなぐ（docs/aoa-route.md）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aoa_phones: Vec<String>,
    /// `aoa_phones` のうち、MTP（ファイル転送）でつながっても AOA に切り替えるスマホ。Android 5.x は
    /// 「充電のみ」を選べず、挿すといつも MTP になるので、MTP は選んだ結果ではない（MTO Link Retro）。
    /// MTO Link が Android 5.x と答えたときに足す。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aoa_mtp_phones: Vec<String>,
    /// この PC の ID（MTO Link とペアにするとき、スマホがどの PC か覚えるのに使う）。初めて要るときに作る。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pc_id: Option<String>,
    /// MTO Link とペアにしたスマホの鍵（USB のシリアル番号 → 16 進）。この鍵で確かめ合ってから同期する。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub aoa_keys: BTreeMap<String, String>,
    /// CD の取り込み。
    #[serde(default)]
    pub cd: CdSettings,
    /// 通知を出すとき。
    #[serde(default)]
    pub notify: NotifySettings,
    /// 変換したファイルの保存（`transcode::TranscodeCache`）。
    #[serde(default)]
    pub cache: CacheSettings,
    /// ライブラリの読み込み。
    #[serde(default)]
    pub scan: ScanSettings,
    /// 再生。
    #[serde(default)]
    pub playback: PlaybackSettings,
    /// ウィンドウを閉じたあとと、Windows の起動のとき。
    #[serde(default)]
    pub background: BackgroundSettings,
    /// 画面の言語が英語か（画面が決めて知らせる）。ウィンドウを出さずに起動したときの通知に使う。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub english: Option<bool>,
}

/// ウィンドウを閉じたあとも動き続けるか（機器をつないだら同期するため）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackgroundSettings {
    /// ウィンドウを閉じても終わらず、通知領域に残る。
    pub close_to_tray: bool,
    /// Windows にサインインしたら、ウィンドウを出さずに通知領域で起動する。
    pub start_at_login: bool,
    /// 初めて閉じたときの「通知領域で動いています」を出した。
    pub tray_hint_shown: bool,
}

impl Default for BackgroundSettings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            start_at_login: false,
            tray_hint_shown: false,
        }
    }
}

/// ライブラリの読み込みの設定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanSettings {
    /// 起動したときに、控えを使ったあとフォルダーを読み直す。
    pub on_start: bool,
    /// 増えた曲の情報（曲名・ジャケット）を MusicBrainz で調べる。
    pub lookup_new: bool,
}

impl Default for ScanSettings {
    fn default() -> Self {
        Self {
            on_start: true,
            lookup_new: true,
        }
    }
}

/// 再生の設定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlaybackSettings {
    /// 出力のサンプリング周波数（Hz）。None なら機器の周波数のまま。
    pub upsample: Option<u32>,
    /// 周波数の変換を、時間をかけて高い品質で行う。
    pub best_quality: bool,
    /// 排他モードで出す（ほかのアプリの音は止まる）。
    pub exclusive: bool,
}

/// CD の取り込みの設定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CdSettings {
    /// 保存先。None ならライブラリのフォルダ。
    pub dir: Option<String>,
    pub format: crate::rip::RipFormat,
    /// 曲名を MusicBrainz で調べるか。
    pub lookup: bool,
    /// ジャケットを Cover Art Archive から取るか。
    pub covers: bool,
    /// 取り込み済みの CD をもう一度取り込むか（false なら飛ばす）。連続取り込みのとき。
    #[serde(default)]
    pub reimport: bool,
    /// MusicBrainz にない CD を照合する CDDB サーバー（`cddb.cgi`）の URL。None なら使わない。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cddb_url: Option<String>,
}

impl Default for CdSettings {
    fn default() -> Self {
        Self {
            dir: None,
            format: Default::default(),
            lookup: true,
            covers: true,
            reimport: false,
            cddb_url: None,
        }
    }
}

/// 通知の設定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotifySettings {
    /// 機器を接続したとき。
    pub connect: bool,
    /// 同期が終わったとき。
    pub sync_done: bool,
}

impl Default for NotifySettings {
    fn default() -> Self {
        Self {
            connect: true,
            sync_done: true,
        }
    }
}

/// 変換したファイルの保存の設定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CacheSettings {
    /// 取っておくか。オフなら同期のたびに消す。
    pub enabled: bool,
    /// 取っておく量の上限（GB）。超えたら古いものから消す。
    pub max_gb: u32,
}

impl Default for CacheSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_gb: 20,
        }
    }
}

/// モバイル連携のフォルダ（`C:\Users\<名前>\CrossDevice\Pixel 7a`）を `links` のキーにする。
pub fn phone_link_key(folder: &std::path::Path) -> String {
    format!("phonelink:{}", folder.to_string_lossy().to_lowercase())
}

impl Settings {
    /// 機器の「同期するアルバム」と、最後に見たアルバムを書き換える。`f` が None を返すものはそのまま。
    /// 同じものが 2 つになったら 1 つにする。
    pub fn map_albums(&mut self, f: impl Fn(&str) -> Option<String>) {
        let apply = |list: &mut Vec<String>| {
            let mut seen = std::collections::HashSet::new();
            let mapped: Vec<String> = list
                .iter()
                .map(|a| f(a).unwrap_or_else(|| a.clone()))
                .collect();
            *list = mapped
                .into_iter()
                .filter(|a| seen.insert(a.clone()))
                .collect();
        };
        for d in self.devices.values_mut() {
            if let Scope::Albums { albums } = &mut d.scope {
                apply(albums);
            }
            if let Some(s) = &mut d.last_seen {
                apply(&mut s.synced_albums);
            }
        }
    }

    /// 既定の置き場所。
    /// この PC の ID。なければ作る（保存は呼んだ側が行う）。
    pub fn ensure_pc_id(&mut self) -> String {
        if let Some(id) = &self.pc_id {
            return id.clone();
        }
        let mut b = [0u8; 16];
        // 乱数が取れなくても、時刻とプロセスで十分ばらける（秘密ではない）。
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        b[..16].copy_from_slice(&(t ^ ((std::process::id() as u128) << 64)).to_le_bytes());
        let id: String = b.iter().map(|x| format!("{x:02x}")).collect();
        self.pc_id = Some(id.clone());
        id
    }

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
    fn scope_toggles_albums() {
        let keys: Vec<String> = ["A/x", "B/y", "C/z"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut s = Scope::All;
        assert!(s.includes("B/y"));
        // 「全部」から1枚外すと、残りを入れた「選んだアルバム」になる。
        s.set("B/y", false, &keys);
        assert_eq!(
            s,
            Scope::Albums {
                albums: vec!["A/x".into(), "C/z".into()]
            }
        );
        assert!(!s.includes("B/y"));
        s.set("B/y", true, &keys);
        assert!(s.includes("B/y"));
        s.set("B/y", true, &keys);
        assert_eq!(
            s,
            Scope::Albums {
                albums: keys.clone()
            },
            "二度入れても重ならない"
        );
        // 古い設定ファイル（scope も on_connect もない）は「全部」「同期の内容を見せる」として読む。
        let old = r#"{"name":"x","kind":"dap","preset":"original","music_dir":""}"#;
        let d: DeviceSettings = serde_json::from_str(old).unwrap();
        assert_eq!(d.scope, Scope::All);
        assert_eq!(d.on_connect, OnConnect::Show);
    }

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
                upsample: Some(192_000),
                playlists: vec!["p-1".into()],
                songs: Vec::new(),
                layout: crate::layout::FolderLayout::Album,
                scope: Scope::default(),
                on_connect: OnConnect::Auto,
                last_sync: None,
                last_seen: None,
                max_bytes: Some(32_000_000_000),
            },
        );
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("\"android\"")
                && text.contains("\"original\"")
                && text.contains("\"auto\""),
            "{text}"
        );

        std::fs::write(&path, b"{broken").unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), Settings::default());
        assert!(path.with_extension("json.broken").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cddb_url_defaults_to_none_and_round_trips() {
        let def = Settings::default();
        assert_eq!(def.cd.cddb_url, None);
        let json = serde_json::to_string(&def).unwrap();
        assert!(!json.contains("cddb_url"), "{json}");

        let mut with_cddb = def;
        with_cddb.cd.cddb_url = Some("http://example.invalid:80/~cddb/cddb.cgi".into());
        let saved = serde_json::to_string(&with_cddb).unwrap();
        let loaded: Settings = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            loaded.cd.cddb_url.as_deref(),
            Some("http://example.invalid:80/~cddb/cddb.cgi")
        );
    }
}
