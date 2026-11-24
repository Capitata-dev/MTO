//! 機器に送るコピーのタグを、標準の形（UTF-8）で書き直す。原本には触れない。
//!
//! 文字化けや、ソフトごとの独自の項目から直して読んだ曲（`Track::tags_repaired`）に使う。
//! 元のタグは全部消してから、直した値で書く。カバー画像は引き継ぐ。
//! - MP3 / WAV / AIFF: ID3v2.4（UTF-8）。WAV は INFO しか読まない機器のために RIFF INFO も UTF-8 で書く。
//! - FLAC / Ogg: Vorbis コメント。MP4: MP4 のタグ。

use crate::library::Track;
use lofty::config::WriteOptions;
use lofty::file::{FileType, TaggedFileExt};
use lofty::picture::Picture;
use lofty::tag::{Accessor, ItemKey, Tag, TagExt, TagType};
use std::io;
use std::path::Path;

fn fill(tag: &mut Tag, track: &Track) {
    let t = &track.tags;
    let e = &track.extra;
    if let Some(v) = &t.title {
        tag.set_title(v.clone());
    }
    if let Some(v) = &t.artist {
        tag.set_artist(v.clone());
    }
    if let Some(v) = &t.album {
        tag.set_album(v.clone());
    }
    if let Some(v) = &t.album_artist {
        tag.insert_text(ItemKey::AlbumArtist, v.clone());
    }
    if let Some(v) = t.track {
        tag.set_track(v);
    }
    if let Some(v) = e.track_total {
        tag.set_track_total(v);
    }
    if let Some(v) = t.disc {
        tag.set_disk(v);
    }
    if let Some(v) = e.disc_total {
        tag.set_disk_total(v);
    }
    if let Some(v) = &e.date {
        tag.insert_text(ItemKey::RecordingDate, v.clone());
    }
    if let Some(v) = &e.genre {
        tag.set_genre(v.clone());
    }
    if let Some(v) = &e.composer {
        tag.insert_text(ItemKey::Composer, v.clone());
    }
    if t.compilation {
        tag.insert_text(ItemKey::FlagCompilation, "1".into());
    }
}

/// `path`（送るためのコピー）のタグを書き直す。
pub fn write_standard_tags(path: &Path, track: &Track) -> io::Result<()> {
    let file = lofty::read_from_path(path).map_err(io::Error::other)?;
    let file_type = file.file_type();
    let primary = file.primary_tag_type();
    let mut pictures: Vec<Picture> = Vec::new();
    for t in file.tags() {
        for p in t.pictures() {
            if !pictures.iter().any(|q| q.data() == p.data()) {
                pictures.push(p.clone());
            }
        }
    }
    let present: Vec<TagType> = file.tags().iter().map(|t| t.tag_type()).collect();
    drop(file);

    for tt in present {
        tt.remove_from_path(path, WriteOptions::default())
            .map_err(io::Error::other)?;
    }

    let mut tag = Tag::new(primary);
    fill(&mut tag, track);
    for p in pictures {
        tag.push_picture(p);
    }
    tag.save_to_path(path, WriteOptions::default())
        .map_err(io::Error::other)?;

    if file_type == FileType::Wav {
        let mut info = Tag::new(TagType::RiffInfo);
        fill(&mut info, track);
        info.save_to_path(path, WriteOptions::default())
            .map_err(io::Error::other)?;
    }
    Ok(())
}

/// 原本を一時ファイルにコピーし、タグを書き直したものを返す。使い終わったら呼び出し側で消す。
pub fn retagged_copy(track: &Track, work_dir: &Path) -> io::Result<std::path::PathBuf> {
    std::fs::create_dir_all(work_dir)?;
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let ext = track
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin");
    let tmp = work_dir.join(format!("retag-{}-{n}.{ext}", std::process::id()));
    std::fs::copy(&track.path, &tmp)?;
    if let Err(e) = write_standard_tags(&tmp, track) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(tmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library;

    #[test]
    fn shift_jis_info_becomes_utf8_id3() {
        let dir = std::env::temp_dir().join(format!("mto-retag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::riff::tests::write_wav_with_info(
            &dir.join("03-x.wav"),
            &[
                (b"INAM", "うんざり蹴ったり"),
                (b"IAAT", "Various Artists"),
                (b"IART", "KOHTA YAMAMOTO"),
                (b"IPRD", "86 オリジナル・サウンドトラック"),
                (b"TRCK", "3/25"),
                (b"TPOS", "2/2"),
            ],
        );
        let lib = library::scan(&dir);
        let t = &lib.tracks[0];
        assert!(t.tags_repaired);
        assert_eq!(t.tags.title.as_deref(), Some("うんざり蹴ったり"));
        assert_eq!(t.tags.track, Some(3));

        let out = retagged_copy(t, &dir.join("work")).unwrap();
        // 書き直したコピーを読み直すと、独自の項目を使わずに同じ値が読める。
        let f = lofty::read_from_path(&out).unwrap();
        let id3 = f.tag(TagType::Id3v2).expect("ID3v2 がある");
        assert_eq!(id3.title().as_deref(), Some("うんざり蹴ったり"));
        assert_eq!(
            id3.album().as_deref(),
            Some("86 オリジナル・サウンドトラック")
        );
        assert_eq!(
            id3.get_string(ItemKey::AlbumArtist),
            Some("Various Artists")
        );
        assert_eq!(
            (id3.track(), id3.track_total(), id3.disk(), id3.disk_total()),
            (Some(3), Some(25), Some(2), Some(2))
        );
        let info = crate::riff::read_info(&out).unwrap().unwrap();
        assert_eq!(info.title.as_deref(), Some("うんざり蹴ったり"));
        assert_eq!(info.legacy_encoding, None, "INFO も UTF-8 で書かれている");
        // 原本はそのまま。
        assert_eq!(
            crate::riff::read_info(&dir.join("03-x.wav"))
                .unwrap()
                .unwrap()
                .legacy_encoding,
            Some("Shift_JIS")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
