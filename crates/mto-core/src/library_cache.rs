//! ライブラリの控え。起動のたびに全部の曲のタグを読み直さないように、読んだ結果をファイルに残す。
//!
//! 置き場所は設定ファイルと同じフォルダの `library-cache.json`。
//! 読み直すとき（`library::scan_reuse`）は、大きさと更新時刻が変わっていない曲のタグをここから使う。

use crate::layout::LayoutTags;
use crate::library::{AudioFormat, ExtraTags, Library, Track};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// 2: 曲の手がかりと MusicBrainz のリリースの ID を足した（1 の控えは使わず、タグを読み直す）。
const VERSION: u32 = 2;

#[derive(Serialize, Deserialize)]
struct CachedTrack {
    path: PathBuf,
    /// ライブラリからの相対パス。追加したフォルダーの曲は頭にフォルダー名が付く（`Library::add_folder`）。
    #[serde(default)]
    rel: Option<PathBuf>,
    format: AudioFormat,
    size: u64,
    /// 更新時刻（UNIX 紀元からのナノ秒）。
    modified: Option<u128>,
    album_artist: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    title: Option<String>,
    track: Option<u32>,
    disc: Option<u32>,
    compilation: bool,
    duration_ms: u64,
    sample_rate: Option<u32>,
    bit_depth: Option<u8>,
    channels: Option<u8>,
    tag_error: Option<String>,
    track_total: Option<u32>,
    disc_total: Option<u32>,
    date: Option<String>,
    genre: Option<String>,
    composer: Option<String>,
    bpm: Option<u32>,
    mood: Option<String>,
    info_encoding: Option<String>,
    tags_repaired: bool,
    #[serde(default)]
    mb_release: Option<String>,
    #[serde(default)]
    key: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    root: PathBuf,
    tracks: Vec<CachedTrack>,
}

/// 既定の置き場所（設定ファイルと同じフォルダ）。
pub fn default_path() -> PathBuf {
    crate::settings::Settings::default_path().with_file_name("library-cache.json")
}

fn to_cached(t: &Track) -> CachedTrack {
    CachedTrack {
        path: t.path.clone(),
        rel: Some(t.rel_path.clone()),
        format: t.format,
        size: t.size,
        modified: t
            .modified
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos()),
        album_artist: t.tags.album_artist.clone(),
        artist: t.tags.artist.clone(),
        album: t.tags.album.clone(),
        title: t.tags.title.clone(),
        track: t.tags.track,
        disc: t.tags.disc,
        compilation: t.tags.compilation,
        duration_ms: t.duration_ms,
        sample_rate: t.sample_rate,
        bit_depth: t.bit_depth,
        channels: t.channels,
        tag_error: t.tag_error.clone(),
        track_total: t.extra.track_total,
        disc_total: t.extra.disc_total,
        date: t.extra.date.clone(),
        genre: t.extra.genre.clone(),
        composer: t.extra.composer.clone(),
        bpm: t.extra.bpm,
        mood: t.extra.mood.clone(),
        info_encoding: t.extra.info_encoding.map(str::to_string),
        tags_repaired: t.tags_repaired,
        mb_release: t.extra.mb_release.clone(),
        key: t.key.clone(),
    }
}

fn from_cached(c: CachedTrack, root: &Path) -> Track {
    Track {
        rel_path: c
            .rel
            .unwrap_or_else(|| c.path.strip_prefix(root).unwrap_or(&c.path).to_path_buf()),
        path: c.path,
        format: c.format,
        size: c.size,
        modified: c.modified.map(|n| {
            UNIX_EPOCH + Duration::new((n / 1_000_000_000) as u64, (n % 1_000_000_000) as u32)
        }),
        tags: LayoutTags {
            album_artist: c.album_artist,
            artist: c.artist,
            album: c.album,
            title: c.title,
            track: c.track,
            disc: c.disc,
            compilation: c.compilation,
        },
        duration_ms: c.duration_ms,
        sample_rate: c.sample_rate,
        bit_depth: c.bit_depth,
        channels: c.channels,
        tag_error: c.tag_error,
        extra: ExtraTags {
            track_total: c.track_total,
            disc_total: c.disc_total,
            date: c.date,
            genre: c.genre,
            composer: c.composer,
            bpm: c.bpm,
            mood: c.mood,
            info_encoding: c
                .info_encoding
                .and_then(|e| encoding_rs::Encoding::for_label(e.as_bytes()))
                .map(|e| e.name()),
            mb_release: c.mb_release,
        },
        tags_repaired: c.tags_repaired,
        key: c.key,
    }
}

/// 控えを書く。
pub fn save(lib: &Library, path: &Path) -> io::Result<()> {
    let file = CacheFile {
        version: VERSION,
        root: lib.root.clone(),
        tracks: lib.tracks.iter().map(to_cached).collect(),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // 読み込みが重なっても書きかけを取り合わないよう、書くたびに別の名前にする。
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}-{n}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec(&file).map_err(io::Error::other)?)?;
    let r = std::fs::rename(&tmp, path);
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// 控えを読む。ないとき、壊れているとき、`root` が違うときは None。
pub fn load(path: &Path, root: &Path) -> Option<Library> {
    let data = std::fs::read(path).ok()?;
    let file: CacheFile = serde_json::from_slice(&data).ok()?;
    if file.version != VERSION || file.root != root {
        return None;
    }
    Some(Library {
        root: file.root,
        tracks: file
            .tracks
            .into_iter()
            .map(|c| from_cached(c, root))
            .collect(),
        errors: Vec::new(),
    })
}

/// 控えの最後の更新時刻。
pub fn saved_at(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("mto-libcache-{}", std::process::id()));
        let root = dir.join("music");
        let mut t = Track {
            path: root.join("A/B/01 x.flac"),
            rel_path: PathBuf::from("A/B/01 x.flac"),
            format: AudioFormat::Flac,
            size: 10,
            modified: Some(UNIX_EPOCH + Duration::new(1_700_000_000, 123)),
            tags: LayoutTags::default(),
            duration_ms: 1000,
            sample_rate: Some(96_000),
            bit_depth: Some(24),
            channels: Some(2),
            tag_error: None,
            extra: ExtraTags::default(),
            tags_repaired: false,
            key: None,
        };
        t.tags.title = Some("x".into());
        t.extra.info_encoding = Some("Shift_JIS");
        let lib = Library {
            root: root.clone(),
            tracks: vec![t],
            errors: Vec::new(),
        };
        let p = dir.join("c.json");
        save(&lib, &p).unwrap();
        let back = load(&p, &root).unwrap();
        assert_eq!(back.tracks[0].modified, lib.tracks[0].modified);
        assert_eq!(back.tracks[0].tags.title.as_deref(), Some("x"));
        assert_eq!(back.tracks[0].extra.info_encoding, Some("Shift_JIS"));
        assert!(load(&p, &dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
