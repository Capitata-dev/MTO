//! アプリの中だけで使う曲の情報（曲名・アルバム名など）。ファイルのタグは書き換えない。
//!
//! 増えた曲を MusicBrainz で調べて当てはめた結果や、アルバムの情報で直したものを置く。
//! 読み込んだライブラリに `apply` で重ねる。重ねた曲は `tags_repaired` を立て、
//! 機器に送るコピーにはこの情報でタグを書く。
//! 置き場所は設定ファイルと同じフォルダの `overrides.json`。

use crate::library::Library;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// 1曲ぶん。None の項目はファイルのタグのまま。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TagOverride {
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub date: Option<String>,
    pub genre: Option<String>,
    /// 当てはめた MusicBrainz のリリース。
    pub release_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Overrides {
    /// 曲の絶対パス → 情報。
    pub tracks: BTreeMap<String, TagOverride>,
}

impl Overrides {
    pub fn default_path() -> PathBuf {
        crate::settings::Settings::default_path().with_file_name("overrides.json")
    }

    /// 読む。なければ空。
    pub fn load_from(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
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

    pub fn set(&mut self, path: &Path, o: TagOverride) {
        self.tracks.insert(path.to_string_lossy().into_owned(), o);
    }

    /// ライブラリに重ねる。
    pub fn apply(&self, lib: &mut Library) {
        if self.tracks.is_empty() {
            return;
        }
        for t in &mut lib.tracks {
            let Some(o) = self.tracks.get(t.path.to_string_lossy().as_ref()) else {
                continue;
            };
            let set = |dst: &mut Option<String>, src: &Option<String>| {
                if let Some(v) = src {
                    *dst = Some(v.clone());
                }
            };
            set(&mut t.tags.album, &o.album);
            set(&mut t.tags.album_artist, &o.album_artist);
            set(&mut t.tags.artist, &o.artist);
            set(&mut t.tags.title, &o.title);
            set(&mut t.extra.date, &o.date);
            set(&mut t.extra.genre, &o.genre);
            if o.track.is_some() {
                t.tags.track = o.track;
            }
            if o.disc.is_some() {
                t.tags.disc = o.disc;
            }
            t.tags_repaired = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutTags;
    use crate::library::{AudioFormat, ExtraTags, Track};

    #[test]
    fn apply_fills_given_fields_only() {
        let t = Track {
            path: PathBuf::from("C:/m/x/Track01.flac"),
            rel_path: PathBuf::from("x/Track01.flac"),
            format: AudioFormat::Flac,
            size: 1,
            modified: None,
            tags: LayoutTags {
                artist: Some("Mio".into()),
                ..Default::default()
            },
            duration_ms: 1000,
            sample_rate: None,
            bit_depth: None,
            channels: None,
            tag_error: None,
            extra: ExtraTags::default(),
            tags_repaired: false,
            key: None,
        };
        let mut lib = Library {
            root: PathBuf::from("C:/m"),
            tracks: vec![t],
            errors: Vec::new(),
        };
        let mut o = Overrides::default();
        o.set(
            Path::new("C:/m/x/Track01.flac"),
            TagOverride {
                title: Some("Morning Light".into()),
                album: Some("Sunday Paper".into()),
                track: Some(1),
                ..Default::default()
            },
        );
        o.apply(&mut lib);
        let t = &lib.tracks[0];
        assert_eq!(t.tags.title.as_deref(), Some("Morning Light"));
        assert_eq!(t.tags.artist.as_deref(), Some("Mio"));
        assert_eq!(t.tags.track, Some(1));
        assert!(t.tags_repaired);
    }
}
