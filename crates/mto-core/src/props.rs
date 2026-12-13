//! プロパティの画面で見せるタグと、書き換え。
//!
//! 見せる値は、ライブラリが読んだ値（文字化けを直したもの）を先に使い、
//! 並べ方に使わない項目（作詞者・並べ替え用の名前・ISRC など）はファイルから読む。
//! 書き換えは原本のタグをその場で直す。WAV と AIFF は書き換えない
//! （RIFF INFO の文字コードがソフトごとに違い、ほかのソフトで読めなくなることがあるため）。

use crate::library::{AudioFormat, Track};
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::tag::{Accessor, ItemKey, ItemValue, Tag, TagExt, TagItem};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

/// 項目の名前（画面との取り決め）と、タグの鍵。
pub const FIELDS: &[(&str, ItemKey)] = &[
    ("title", ItemKey::TrackTitle),
    ("artist", ItemKey::TrackArtist),
    ("album", ItemKey::AlbumTitle),
    ("album_artist", ItemKey::AlbumArtist),
    ("composer", ItemKey::Composer),
    ("lyricist", ItemKey::Lyricist),
    ("genre", ItemKey::Genre),
    ("date", ItemKey::RecordingDate),
    ("track", ItemKey::TrackNumber),
    ("track_total", ItemKey::TrackTotal),
    ("disc", ItemKey::DiscNumber),
    ("disc_total", ItemKey::DiscTotal),
    ("artist_sort", ItemKey::TrackArtistSortOrder),
    ("album_artist_sort", ItemKey::AlbumArtistSortOrder),
    ("isrc", ItemKey::Isrc),
    ("label", ItemKey::Label),
    ("mb_release", ItemKey::MusicBrainzReleaseId),
    ("mb_recording", ItemKey::MusicBrainzRecordingId),
];

/// 1つの項目に複数の人を書くときの区切り。
pub const SEPARATOR: &str = "; ";

/// 人を並べる項目（1人ずつ別の値として書く）。
fn is_people(name: &str) -> bool {
    matches!(name, "composer" | "lyricist")
}

/// 書き換えられる形式か。
pub fn editable(format: AudioFormat) -> bool {
    !matches!(format, AudioFormat::Wav | AudioFormat::Aiff)
}

/// 1曲の項目。値のないものは入れない。
pub fn read(track: &Track) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    // ファイルから読む（並べ方に使わない項目のため）。
    if let Ok(file) = lofty::read_from_path(&track.path)
        && let Some(tag) = file.primary_tag().or_else(|| file.first_tag())
    {
        for (name, key) in FIELDS {
            let values: Vec<&str> = tag
                .get_strings(*key)
                .filter(|s| !s.trim().is_empty())
                .collect();
            if !values.is_empty() {
                out.insert(name.to_string(), values.join(SEPARATOR));
            }
        }
    }
    // ライブラリが読んだ値（直したもの）で上書きする。
    let t = &track.tags;
    let e = &track.extra;
    let lib: [(&str, Option<String>); 10] = [
        ("title", t.title.clone()),
        ("artist", t.artist.clone()),
        ("album", t.album.clone()),
        ("album_artist", t.album_artist.clone()),
        ("track", t.track.map(|n| n.to_string())),
        ("disc", t.disc.map(|n| n.to_string())),
        ("track_total", e.track_total.map(|n| n.to_string())),
        ("disc_total", e.disc_total.map(|n| n.to_string())),
        ("date", e.date.clone()),
        ("genre", e.genre.clone()),
    ];
    for (name, v) in lib {
        if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
            out.insert(name.to_string(), v);
        }
    }
    if !out.contains_key("composer")
        && let Some(c) = e.composer.clone().filter(|c| !c.trim().is_empty())
    {
        out.insert("composer".into(), c);
    }
    out
}

/// 変えた項目だけを書く。空の値はその項目を消す。
pub fn write(path: &Path, changes: &BTreeMap<String, String>) -> io::Result<()> {
    let mut file = lofty::read_from_path(path).map_err(io::Error::other)?;
    let tag_type = file.primary_tag_type();
    if file.tag(tag_type).is_none() {
        file.insert_tag(Tag::new(tag_type));
    }
    let tag = file
        .tag_mut(tag_type)
        .ok_or_else(|| io::Error::other(crate::msg!("タグを作れません", "Can’t create tags")))?;
    for (name, value) in changes {
        let Some((_, key)) = FIELDS.iter().find(|(n, _)| n == name) else {
            continue;
        };
        let value = value.trim();
        match name.as_str() {
            "track" | "track_total" | "disc" | "disc_total" => {
                let n = if value.is_empty() {
                    None
                } else {
                    Some(value.parse::<u32>().map_err(|_| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            crate::msg!(
                                "「{value}」は数ではありません",
                                "“{value}” isn’t a number"
                            ),
                        )
                    })?)
                };
                match (name.as_str(), n) {
                    ("track", Some(n)) => tag.set_track(n),
                    ("track", None) => tag.remove_track(),
                    ("track_total", Some(n)) => tag.set_track_total(n),
                    ("track_total", None) => tag.remove_track_total(),
                    ("disc", Some(n)) => tag.set_disk(n),
                    ("disc", None) => tag.remove_disk(),
                    ("disc_total", Some(n)) => tag.set_disk_total(n),
                    _ => tag.remove_disk_total(),
                }
            }
            _ => {
                tag.remove_key(*key);
                if value.is_empty() {
                    continue;
                }
                if is_people(name) {
                    for p in value.split(';').map(str::trim).filter(|p| !p.is_empty()) {
                        tag.push(TagItem::new(*key, ItemValue::Text(p.to_string())));
                    }
                } else {
                    tag.insert_text(*key, value.to_string());
                }
            }
        }
    }
    tag.save_to_path(path, WriteOptions::default())
        .map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rip::{FlacWriter, RipMeta, write_tags};

    #[test]
    fn writes_changes_and_people_one_by_one() {
        let dir = std::env::temp_dir().join(format!("mto-props-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        // 無音の短い FLAC を作る。
        let mut w = FlacWriter::create(&dir.join("a.flac"), 588).unwrap();
        w.write(&[0u8; 2352]).unwrap();
        let path = w.finish().unwrap();
        let meta = RipMeta {
            title: "前".into(),
            track: 1,
            ..Default::default()
        };
        write_tags(&path, &meta, None).unwrap();

        let mut changes = BTreeMap::new();
        changes.insert("title".to_string(), "後".to_string());
        changes.insert("lyricist".to_string(), "A; B".to_string());
        changes.insert("disc".to_string(), "2".to_string());
        write(&path, &changes).unwrap();

        let file = lofty::read_from_path(&path).unwrap();
        let tag = file.primary_tag().unwrap();
        assert_eq!(tag.title().as_deref(), Some("後"));
        assert_eq!(
            tag.get_strings(ItemKey::Lyricist).collect::<Vec<_>>(),
            ["A", "B"]
        );
        assert_eq!(tag.disk(), Some(2));
        assert_eq!(tag.track(), Some(1));

        changes.clear();
        changes.insert("disc".to_string(), "x".to_string());
        assert!(write(&path, &changes).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
