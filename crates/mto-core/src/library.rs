//! PC の音楽フォルダを読む。

use crate::layout::{self, LayoutOptions, LayoutTags};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::{Accessor, ItemKey};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// 音声の形式（ファイルの拡張子と中身から判断）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AudioFormat {
    Flac,
    Mp3,
    /// MP4 コンテナの AAC（中身を読めなかったときもこれ）。
    M4a,
    /// MP4 コンテナの ALAC。
    Alac,
    Aac,
    Opus,
    Vorbis,
    Wav,
    Aiff,
    WavPack,
    Ape,
    Dsf,
    Dff,
}

impl AudioFormat {
    /// 拡張子から判断する。音声でなければ None。
    pub fn from_extension(ext: &str) -> Option<Self> {
        Some(match ext.to_ascii_lowercase().as_str() {
            "flac" => Self::Flac,
            "mp3" => Self::Mp3,
            "m4a" | "mp4" | "alac" => Self::M4a,
            "aac" => Self::Aac,
            "opus" => Self::Opus,
            "ogg" | "oga" => Self::Vorbis,
            "wav" => Self::Wav,
            "aif" | "aiff" | "aifc" => Self::Aiff,
            "wv" => Self::WavPack,
            "ape" => Self::Ape,
            "dsf" => Self::Dsf,
            "dff" => Self::Dff,
            _ => return None,
        })
    }

    /// 機器に置くときの拡張子（変換しない場合）。
    pub fn extension(self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::Mp3 => "mp3",
            Self::M4a | Self::Alac => "m4a",
            Self::Aac => "aac",
            Self::Opus => "opus",
            Self::Vorbis => "ogg",
            Self::Wav => "wav",
            Self::Aiff => "aiff",
            Self::WavPack => "wv",
            Self::Ape => "ape",
            Self::Dsf => "dsf",
            Self::Dff => "dff",
        }
    }
}

/// ライブラリの1曲。
#[derive(Debug, Clone)]
pub struct Track {
    /// PC 上の絶対パス。
    pub path: PathBuf,
    /// ライブラリのフォルダからの相対パス。
    pub rel_path: PathBuf,
    pub format: AudioFormat,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub tags: LayoutTags,
    pub duration_ms: u64,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    /// タグを読めなかったときの理由。曲そのものは扱う（ファイル名で並べる）。
    pub tag_error: Option<String>,
    /// 並べ方には使わないが、機器に送るコピーへ書き直すタグ。
    pub extra: ExtraTags,
    /// タグを直して読んだか（文字化けを直した、独自の項目から読んだ、など）。
    /// そのときは、機器に送るコピーに標準の形（UTF-8）でタグを書き直す。
    pub tags_repaired: bool,
    /// 曲の手がかり（音声の中身から求める値。`audio_key`）。読めなければ None。
    pub key: Option<String>,
}

/// 並べ方には使わないタグ。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtraTags {
    pub track_total: Option<u32>,
    pub disc_total: Option<u32>,
    pub date: Option<String>,
    pub genre: Option<String>,
    pub composer: Option<String>,
    /// テンポ（BPM）。自動プレイリストの「雰囲気」で使う。
    pub bpm: Option<u32>,
    /// ムードのタグ（`Calm` など、そのままの文字）。
    pub mood: Option<String>,
    /// 元の WAV の RIFF INFO の文字コード（UTF-8 以外のとき。`Shift_JIS` など）。
    pub info_encoding: Option<&'static str>,
    /// MusicBrainz のリリースの ID（`MUSICBRAINZ_ALBUMID`）。
    pub mb_release: Option<String>,
}

impl Track {
    /// 元のファイル名（拡張子なし）。
    pub fn stem(&self) -> String {
        self.path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// 読み込みの結果。
#[derive(Debug, Default, Clone)]
pub struct Library {
    pub root: PathBuf,
    pub tracks: Vec<Track>,
    /// 開けなかったフォルダやファイル。
    pub errors: Vec<(PathBuf, String)>,
}

/// フォルダの下を全部たどって曲を集める。隠しフォルダ（名前が `.` で始まるもの）は飛ばす。
pub fn scan(root: &Path) -> Library {
    scan_with(root, |_, _, _| {})
}

/// `scan` と同じ。先に曲のファイルを数え、タグを1曲読むたびに
/// `progress(読んだ曲数, 曲の総数, 読んだ曲)` を呼ぶ。
pub fn scan_with(root: &Path, progress: impl FnMut(usize, usize, &Track)) -> Library {
    scan_reuse(root, None, progress)
}

/// `scan_with` と同じ。`prev`（前に読んだライブラリ）に、大きさと更新時刻が同じファイルがあれば、
/// タグを読み直さずにそれを使う。
/// 追加したフォルダーの曲に付ける頭の名前。フォルダー名で、`taken`（使っている名前、小文字）と重なれば
/// 「 (2)」などを付ける。
pub fn folder_prefix(root: &Path, taken: &std::collections::HashSet<String>) -> String {
    let base = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Music".to_string());
    let mut name = base.clone();
    let mut n = 2;
    while taken.contains(&name.to_lowercase()) {
        name = format!("{base} ({n})");
        n += 1;
    }
    name
}

impl Library {
    /// いちばん上の名前（相対パスの最初の部分、小文字）。
    pub fn top_names(&self) -> std::collections::HashSet<String> {
        self.tracks
            .iter()
            .filter_map(|t| t.rel_path.components().next())
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    }

    /// ほかのフォルダーで読んだ曲を足す。相対パス（曲の ID）の頭に `prefix` を付ける。
    pub fn add_folder(&mut self, other: Library, prefix: &str) {
        for mut t in other.tracks {
            t.rel_path = Path::new(prefix).join(&t.rel_path);
            self.tracks.push(t);
        }
        self.errors.extend(other.errors);
    }
}

pub fn scan_reuse(
    root: &Path,
    prev: Option<&Library>,
    mut progress: impl FnMut(usize, usize, &Track),
) -> Library {
    let known: std::collections::HashMap<&Path, &Track> = prev
        .map(|l| l.tracks.iter().map(|t| (t.path.as_path(), t)).collect())
        .unwrap_or_default();
    let mut lib = Library {
        root: root.to_path_buf(),
        ..Default::default()
    };
    let walker = walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'));
    let mut found = Vec::new();
    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                let p = e
                    .path()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| root.to_path_buf());
                lib.errors.push((p, e.to_string()));
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(format) = path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(AudioFormat::from_extension)
        else {
            continue;
        };
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(e) => {
                lib.errors.push((path.to_path_buf(), e.to_string()));
                continue;
            }
        };
        found.push((path.to_path_buf(), format, meta));
    }
    let total = found.len();
    for (i, (path, format, meta)) in found.into_iter().enumerate() {
        let path = path.as_path();
        if let Some(old) = known.get(path)
            && old.size == meta.len()
            && old.modified == meta.modified().ok()
        {
            let mut t = (*old).clone();
            t.rel_path = path.strip_prefix(root).unwrap_or(path).to_path_buf();
            if t.key.is_none() {
                t.key = crate::audio_key::audio_key(path, t.format);
            }
            progress(i + 1, total, &t);
            lib.tracks.push(t);
            continue;
        }
        let mut track = Track {
            path: path.to_path_buf(),
            rel_path: path.strip_prefix(root).unwrap_or(path).to_path_buf(),
            format,
            size: meta.len(),
            modified: meta.modified().ok(),
            tags: LayoutTags::default(),
            duration_ms: 0,
            sample_rate: None,
            bit_depth: None,
            channels: None,
            tag_error: None,
            extra: ExtraTags::default(),
            tags_repaired: false,
            key: None,
        };
        read_tags(&mut track);
        track.key = crate::audio_key::audio_key(path, track.format);
        progress(i + 1, total, &track);
        lib.tracks.push(track);
    }
    lib.tracks.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    lib
}

/// ライブラリの外にある 1 曲のタグを読む（ドロップで追加するとき、置き場所を決めるのに使う）。
pub fn read_one(path: &Path) -> Option<Track> {
    let format = path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(AudioFormat::from_extension)?;
    let meta = std::fs::metadata(path).ok()?;
    let mut track = Track {
        path: path.to_path_buf(),
        rel_path: path.file_name().map(PathBuf::from).unwrap_or_default(),
        format,
        size: meta.len(),
        modified: meta.modified().ok(),
        tags: LayoutTags::default(),
        duration_ms: 0,
        sample_rate: None,
        bit_depth: None,
        channels: None,
        tag_error: None,
        extra: ExtraTags::default(),
        tags_repaired: false,
        key: None,
    };
    read_tags(&mut track);
    Some(track)
}

fn read_tags(track: &mut Track) {
    // DSF / DFF は lofty が読めないので、サンプルレートだけ自分で読み、並べ方はファイル名で行う。
    if matches!(track.format, AudioFormat::Dsf | AudioFormat::Dff) {
        if track.format == AudioFormat::Dsf
            && let Some((rate, ch)) = read_dsf_header(&track.path)
        {
            track.sample_rate = Some(rate);
            track.channels = Some(ch);
            track.bit_depth = Some(1);
        }
        track.tag_error = Some(crate::msg!(
            "DSD のタグの読み取りには対応していません",
            "Reading DSD tags isn’t supported"
        ));
        return;
    }
    let file = match lofty::read_from_path(&track.path) {
        Ok(f) => f,
        Err(e) => {
            track.tag_error = Some(e.to_string());
            return;
        }
    };
    // MP4 は中身が ALAC か AAC かを見分ける。
    if track.format == AudioFormat::M4a && is_alac(&track.path) {
        track.format = AudioFormat::Alac;
    }
    let props = file.properties();
    track.duration_ms = props.duration().as_millis() as u64;
    track.sample_rate = props.sample_rate();
    track.bit_depth = props.bit_depth();
    track.channels = props.channels();

    // lofty が読めたタグ。文字が壊れた値（U+FFFD を含む）は読めなかったものとして扱う。
    let clean = |v: Option<String>| v.filter(|s| !s.trim().is_empty() && !s.contains('\u{FFFD}'));
    let s = |v: Option<std::borrow::Cow<'_, str>>| clean(v.map(|c| c.into_owned()));
    if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
        track.tags = LayoutTags {
            album_artist: clean(tag.get_string(ItemKey::AlbumArtist).map(str::to_string)),
            artist: s(tag.artist()),
            album: s(tag.album()),
            title: s(tag.title()),
            track: tag.track(),
            disc: tag.disk(),
            compilation: tag
                .get_string(ItemKey::FlagCompilation)
                .is_some_and(|v| matches!(v.trim(), "1" | "true" | "True" | "TRUE")),
        };
        track.extra = ExtraTags {
            track_total: tag.track_total(),
            disc_total: tag.disk_total(),
            date: clean(
                tag.get_string(ItemKey::RecordingDate)
                    .or_else(|| tag.get_string(ItemKey::Year))
                    .map(str::to_string),
            ),
            genre: s(tag.genre()),
            composer: clean(tag.get_string(ItemKey::Composer).map(str::to_string)),
            bpm: tag
                .get_string(ItemKey::IntegerBpm)
                .or_else(|| tag.get_string(ItemKey::Bpm))
                .and_then(parse_bpm),
            mood: clean(tag.get_string(ItemKey::Mood).map(str::to_string)),
            info_encoding: None,
            mb_release: clean(
                tag.get_string(ItemKey::MusicBrainzReleaseId)
                    .map(|s| s.trim().to_ascii_lowercase()),
            ),
        };
    }

    // WAV の RIFF INFO は自分で読む（文字コードの推定と、ソフトごとの独自の項目のため）。
    if track.format == AudioFormat::Wav
        && let Ok(Some(info)) = crate::riff::read_info(&track.path)
    {
        merge_riff_info(track, info);
    }

    // Latin-1 として読まれて文字化けした値を直す（ID3v1 や、ID3v2.3 に Shift_JIS を入れたものなど）。
    let t = &mut track.tags;
    let e = &mut track.extra;
    if crate::tagtext::repair_mojibake(&mut [
        &mut t.title,
        &mut t.artist,
        &mut t.album,
        &mut t.album_artist,
        &mut e.genre,
        &mut e.composer,
    ]) {
        track.tags_repaired = true;
    }
}

/// BPM のタグを数にする（`120`、`120.5`、`120 BPM` など）。0 や大きすぎる値は無いものとする。
fn parse_bpm(v: &str) -> Option<u32> {
    let n: String = v
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let f: f64 = n.parse().ok()?;
    let r = f.round() as u32;
    (20..=400).contains(&r).then_some(r)
}

/// RIFF INFO の値で、足りないところを埋める。
/// lofty が読めた値（ID3 チャンクなど UTF-8 で書けるもの）を優先し、INFO で補う。
fn merge_riff_info(track: &mut Track, info: crate::riff::RiffInfo) {
    track.extra.info_encoding = info.legacy_encoding;
    let t = &mut track.tags;
    let e = &mut track.extra;
    let mut filled = false;
    let mut fill = |dst: &mut Option<String>, src: Option<String>| {
        if dst.is_none() && src.is_some() {
            *dst = src;
            filled = true;
        }
    };
    fill(&mut t.title, info.title);
    fill(&mut t.artist, info.artist);
    fill(&mut t.album, info.album);
    fill(&mut t.album_artist, info.album_artist);
    fill(&mut e.date, info.date);
    fill(&mut e.genre, info.genre);
    fill(&mut e.composer, info.composer);
    let mut fill_n = |dst: &mut Option<u32>, src: Option<u32>| {
        if dst.is_none() && src.is_some() {
            *dst = src;
            filled = true;
        }
    };
    fill_n(&mut t.track, info.track);
    fill_n(&mut t.disc, info.disc);
    fill_n(&mut e.track_total, info.track_total);
    fill_n(&mut e.disc_total, info.disc_total);
    // INFO から読んだ値があり、それが UTF-8 でない文字コードか独自の項目なら、送るコピーのタグを書き直す。
    if filled && (info.legacy_encoding.is_some() || info.used_nonstandard) {
        track.tags_repaired = true;
    }
}

fn is_alac(path: &Path) -> bool {
    use lofty::config::ParseOptions;
    use lofty::mp4::{Mp4Codec, Mp4File};
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    Mp4File::read_from(&mut f, ParseOptions::new().read_tags(false))
        .is_ok_and(|m| m.properties().codec() == Some(Mp4Codec::ALAC))
}

/// DSF の fmt チャンクから (サンプルレート, チャンネル数) を読む。
fn read_dsf_header(path: &Path) -> Option<(u32, u8)> {
    use std::io::Read;
    let mut b = [0u8; 64];
    std::fs::File::open(path).ok()?.read_exact(&mut b).ok()?;
    if &b[0..4] != b"DSD " || &b[28..32] != b"fmt " {
        return None;
    }
    let ch = u32::from_le_bytes(b[52..56].try_into().ok()?);
    let rate = u32::from_le_bytes(b[56..60].try_into().ok()?);
    Some((rate, ch.min(255) as u8))
}

/// アルバムを見分ける鍵。機器の中のフォルダ名と同じ「アルバムアーティスト/アルバム」。
pub fn album_key(t: &Track) -> String {
    let p = layout::device_path(&t.tags, "", "", false, &LayoutOptions::default());
    format!("{}/{}", p[0], p[1])
}

/// 複数枚組の別の盤がもうライブラリにあれば、その盤のアルバムアーティストを返す。
/// 盤ごとに別の日に取り込んで名前の付け方が食い違っても、1枚のアルバムにまとまるようにする。
pub fn sibling_album_artist(
    tracks: &[Track],
    album: &str,
    disc: u32,
    disc_total: u32,
) -> Option<String> {
    if disc_total < 2 {
        return None;
    }
    tracks
        .iter()
        .find(|t| {
            t.tags.album.as_deref() == Some(album)
                && t.tags.disc.is_some_and(|d| d != disc)
                && t.extra.disc_total == Some(disc_total)
                && t.tags.album_artist.is_some()
        })
        .and_then(|t| t.tags.album_artist.clone())
}

/// アルバム1枚分のまとめ。
#[derive(Debug, Clone, serde::Serialize)]
pub struct AlbumInfo {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub year: Option<String>,
    pub tracks: usize,
    pub bytes: u64,
    /// 曲の番号（`Library::tracks` の添え字）。ジャケットを探すのに使う。
    #[serde(skip)]
    pub track_indexes: Vec<usize>,
}

impl Library {
    /// アルバムごとにまとめる。アーティスト、アルバム名の順に並べる。
    pub fn albums(&self) -> Vec<AlbumInfo> {
        let mut map: HashMap<String, AlbumInfo> = HashMap::new();
        for (i, t) in self.tracks.iter().enumerate() {
            let key = album_key(t);
            let e = map.entry(key.clone()).or_insert_with(|| {
                let (artist, title) = key.split_once('/').unwrap_or((&key, ""));
                AlbumInfo {
                    key: key.clone(),
                    title: title.to_string(),
                    artist: artist.to_string(),
                    year: None,
                    tracks: 0,
                    bytes: 0,
                    track_indexes: Vec::new(),
                }
            });
            e.tracks += 1;
            e.bytes += t.size;
            e.track_indexes.push(i);
            if e.year.is_none() {
                e.year = t.extra.date.as_ref().map(|d| d.chars().take(4).collect());
            }
        }
        let mut v: Vec<AlbumInfo> = map.into_values().collect();
        v.sort_by(|a, b| {
            (a.artist.to_lowercase(), a.title.to_lowercase())
                .cmp(&(b.artist.to_lowercase(), b.title.to_lowercase()))
        });
        v
    }

    /// 条件に合う曲だけの `Library` を作る（入れる範囲で絞るとき）。
    pub fn subset(&self, keep: impl Fn(&Track) -> bool) -> Library {
        Library {
            root: self.root.clone(),
            tracks: self.tracks.iter().filter(|t| keep(t)).cloned().collect(),
            errors: Vec::new(),
        }
    }
}

/// 曲ごとの、機器の音楽フォルダからの相対パスを決める。
/// 複数枚組かどうかはアルバム単位で判断する（どれかの曲のディスク番号が 2 以上なら複数枚組）。
pub fn device_paths(tracks: &[Track], opts: &LayoutOptions) -> Vec<Vec<String>> {
    let exts: Vec<&str> = tracks.iter().map(|t| t.format.extension()).collect();
    device_paths_with(tracks, opts, &exts)
}

/// `device_paths` の、機器に置く拡張子を曲ごとに渡せる版（変換するときに使う）。
pub fn device_paths_with(
    tracks: &[Track],
    opts: &LayoutOptions,
    exts: &[&str],
) -> Vec<Vec<String>> {
    if opts.folders == layout::FolderLayout::SameAsLibrary {
        return tracks
            .iter()
            .zip(exts)
            .map(|(t, ext)| same_as_library(t, ext))
            .collect();
    }
    let album_key = |t: &Track| {
        let first = layout::device_path(&t.tags, "", "", false, &LayoutOptions::default());
        (first[0].clone(), first[1].clone())
    };
    let mut multi: HashMap<(String, String), bool> = HashMap::new();
    for t in tracks {
        let m = multi.entry(album_key(t)).or_default();
        // ディスク番号が 2 以上、または「全 2 枚」のように総数が 2 以上なら複数枚組。
        *m |= t.tags.disc.is_some_and(|d| d > 1) || t.extra.disc_total.is_some_and(|d| d > 1);
    }
    tracks
        .iter()
        .zip(exts)
        .map(|(t, ext)| {
            let m = multi.get(&album_key(t)).copied().unwrap_or(false);
            layout::device_path(&t.tags, &t.stem(), ext, m, opts)
        })
        .collect()
}

/// ライブラリの中と同じ場所。フォルダー名は機器で使える形にし、拡張子だけ置き換える。
fn same_as_library(t: &Track, ext: &str) -> Vec<String> {
    let parts: Vec<String> = t
        .rel_path
        .parent()
        .into_iter()
        .flat_map(|p| p.components())
        .filter_map(|c| match c {
            std::path::Component::Normal(n) => {
                Some(layout::sanitize_component(&n.to_string_lossy()))
            }
            _ => None,
        })
        .collect();
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    parts
        .into_iter()
        .chain(std::iter::once(layout::sanitize_file_name(&t.stem(), &ext)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::config::WriteOptions;
    use lofty::tag::{Tag, TagExt, TagType};

    /// 0.1 秒の無音 WAV を書く。
    fn write_wav(path: &Path) {
        let rate = 44_100u32;
        let samples = rate / 10;
        let data_len = samples * 4;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_len).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes()); // PCM
        b.extend_from_slice(&2u16.to_le_bytes()); // ステレオ
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_len.to_le_bytes());
        b.resize(b.len() + data_len as usize, 0);
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn second_disc_follows_the_first() {
        let t = |aa: &str, album: &str, disc: u32, total: u32| Track {
            path: PathBuf::new(),
            rel_path: PathBuf::new(),
            format: AudioFormat::Flac,
            size: 0,
            modified: None,
            tags: LayoutTags {
                album_artist: Some(aa.into()),
                album: Some(album.into()),
                disc: Some(disc),
                ..Default::default()
            },
            duration_ms: 0,
            sample_rate: None,
            bit_depth: None,
            channels: None,
            tag_error: None,
            extra: ExtraTags {
                disc_total: Some(total),
                ..Default::default()
            },
            tags_repaired: false,
            key: None,
        };
        let lib = vec![t("A / B", "OST", 2, 2), t("C", "Other", 1, 2)];
        assert_eq!(
            sibling_album_artist(&lib, "OST", 1, 2).as_deref(),
            Some("A / B")
        );
        assert_eq!(
            sibling_album_artist(&lib, "OST", 2, 2),
            None,
            "同じ盤は手本にしない"
        );
        assert_eq!(
            sibling_album_artist(&lib, "OST", 1, 1),
            None,
            "1枚ものは関係ない"
        );
        assert_eq!(
            sibling_album_artist(&lib, "OST", 1, 3),
            None,
            "枚数が違えば別の組"
        );
    }

    fn tag_wav(path: &Path, aa: &str, album: &str, title: &str, track: u32, disc: u32) {
        let mut tag = Tag::new(TagType::Id3v2);
        tag.insert_text(ItemKey::AlbumArtist, aa.into());
        tag.set_artist(aa.into());
        tag.set_album(album.into());
        tag.set_title(title.into());
        tag.set_track(track);
        tag.set_disk(disc);
        tag.save_to_path(path, WriteOptions::default()).unwrap();
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mto-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn added_folders_get_a_unique_prefix() {
        let a = temp_dir("lib-a");
        let b = temp_dir("lib-b").join("Rock");
        std::fs::create_dir_all(a.join("Rock")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        write_wav(&a.join("Rock/one.wav"));
        write_wav(&b.join("two.wav"));
        let mut lib = scan(&a);
        let other = scan(&b);
        let prefix = folder_prefix(&b, &lib.top_names());
        assert_eq!(prefix, "Rock (2)", "同じ名前のフォルダーと重ならない");
        lib.add_folder(other, &prefix);
        let rels: Vec<String> = lib
            .tracks
            .iter()
            .map(|t| t.rel_path.to_string_lossy().replace('\\', "/"))
            .collect();
        assert!(rels.contains(&"Rock/one.wav".to_string()));
        assert!(rels.contains(&"Rock (2)/two.wav".to_string()));
        assert!(lib.tracks.iter().all(|t| t.path.exists()));
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(b.parent().unwrap());
    }

    #[test]
    fn scans_audio_and_reads_tags() {
        let root = temp_dir("scan");
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        write_wav(&root.join("a/b/one.wav"));
        tag_wav(
            &root.join("a/b/one.wav"),
            "アーティスト",
            "アルバム",
            "曲その1",
            1,
            1,
        );
        write_wav(&root.join("a/plain.wav"));
        write_wav(&root.join(".hidden/skip.wav"));
        std::fs::write(root.join("a/cover.jpg"), b"x").unwrap();

        let lib = scan(&root);
        let names: Vec<_> = lib
            .tracks
            .iter()
            .map(|t| t.rel_path.to_string_lossy().replace('\\', "/"))
            .collect();
        assert_eq!(names, ["a/b/one.wav", "a/plain.wav"]);
        let one = &lib.tracks[0];
        assert_eq!(one.tags.album.as_deref(), Some("アルバム"));
        assert_eq!(one.tags.track, Some(1));
        assert_eq!(one.sample_rate, Some(44_100));
        assert_eq!(one.duration_ms, 100);

        let paths = device_paths(&lib.tracks, &LayoutOptions::default());
        assert_eq!(paths[0].join("/"), "アーティスト/アルバム/01 曲その1.wav");
        assert_eq!(paths[1].join("/"), "Unknown Artist/Unknown Album/plain.wav");
        let same = LayoutOptions {
            folders: layout::FolderLayout::SameAsLibrary,
            ..Default::default()
        };
        let paths = device_paths_with(&lib.tracks, &same, &["flac", "wav"]);
        assert_eq!(paths[0].join("/"), "a/b/one.flac");
        assert_eq!(paths[1].join("/"), "a/plain.wav");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn multi_disc_is_decided_per_album() {
        let root = temp_dir("multi");
        for (f, title, disc, tr) in [("d1t1.wav", "First", 1, 1), ("d2t1.wav", "Second", 2, 1)] {
            write_wav(&root.join(f));
            tag_wav(&root.join(f), "A", "Box", title, tr, disc);
        }
        write_wav(&root.join("single.wav"));
        tag_wav(&root.join("single.wav"), "A", "Single", "S", 1, 1);
        let lib = scan(&root);
        let paths: Vec<_> = device_paths(&lib.tracks, &LayoutOptions::default())
            .iter()
            .map(|p| p.join("/"))
            .collect();
        assert_eq!(
            paths,
            [
                "A/Box/1-01 First.wav",
                "A/Box/2-01 Second.wav",
                "A/Single/01 S.wav"
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
