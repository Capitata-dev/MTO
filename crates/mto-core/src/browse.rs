//! ライブラリの見方（サイドバーの「最近追加した曲」「アーティスト」「曲」「ジャンル」「作曲者」「フォルダー」）。
//!
//! どれも `Library::tracks` の添え字を返すだけで、画面の形は持たない。
//! 曲の id（ライブラリからの相対パス、`/` 区切り）は `track_id` で作る。

use crate::layout::{UNKNOWN_ARTIST, VARIOUS_ARTISTS};
use crate::library::{Library, Track, album_key};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::UNIX_EPOCH;

/// 曲の id（ライブラリからの相対パス、`/` 区切り）。再生や機器ごとの状態と同じ鍵。
pub fn track_id(t: &Track) -> String {
    t.rel_path.to_string_lossy().replace('\\', "/")
}

/// 曲のタイトル（タグがなければファイル名）。
pub fn title_of(t: &Track) -> String {
    t.tags.title.clone().unwrap_or_else(|| t.stem())
}

/// 曲のアーティスト（なければアルバムアーティスト、どちらもなければ Unknown Artist）。
pub fn artist_of(t: &Track) -> String {
    t.tags
        .artist
        .clone()
        .or_else(|| t.tags.album_artist.clone())
        .unwrap_or_else(|| UNKNOWN_ARTIST.to_string())
}

/// 年（日付のタグの先頭 4 桁）。
pub fn year_of(t: &Track) -> Option<String> {
    t.extra
        .date
        .as_ref()
        .map(|d| d.chars().take(4).collect::<String>())
        .filter(|y| y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()))
}

/// ライブラリに入った時刻（ファイルの更新日時。UNIX 秒）。
pub fn added_of(t: &Track) -> Option<u64> {
    t.modified
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

/// 曲が入っているフォルダ（ライブラリからの相対パス、`/` 区切り。いちばん上なら空）。
pub fn folder_of(t: &Track) -> String {
    t.rel_path
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

/// 1 つのタグに複数の名前が入っているとき（`A; B`、`A / B` の ID3v2.4 の区切りなど）に分ける。
fn split_names(v: &str) -> Vec<String> {
    v.split(['\0', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// まとめ方。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GroupBy {
    /// 曲のアーティスト（参加した曲があればそこにも出る）。
    Artist,
    /// アルバムアーティスト（Various Artists は 1 つにまとまる）。
    AlbumArtist,
    Genre,
    Composer,
    Year,
}

/// まとめた 1 組（アーティスト 1 人、ジャンル 1 つなど）。
#[derive(Debug, Clone, Serialize)]
pub struct Group {
    pub name: String,
    pub albums: usize,
    pub tracks: usize,
    pub duration_ms: u64,
    /// 含まれるアルバムの鍵（`library::album_key`）。ジャケットを並べるのに使う。
    pub album_keys: Vec<String>,
    #[serde(skip)]
    pub track_indexes: Vec<usize>,
}

fn names_for(t: &Track, by: GroupBy) -> Vec<String> {
    let v = match by {
        GroupBy::Artist => return split_names(&artist_of(t)),
        GroupBy::AlbumArtist => {
            if t.tags.compilation {
                return vec![VARIOUS_ARTISTS.to_string()];
            }
            return vec![
                t.tags
                    .album_artist
                    .clone()
                    .or_else(|| t.tags.artist.clone())
                    .unwrap_or_else(|| UNKNOWN_ARTIST.to_string()),
            ];
        }
        GroupBy::Genre => t.extra.genre.as_deref().map(split_names),
        GroupBy::Composer => t.extra.composer.as_deref().map(split_names),
        GroupBy::Year => year_of(t).map(|y| vec![y]),
    };
    v.unwrap_or_default()
}

/// 曲をまとめる。名前の順（大文字・小文字は区別しない）。年だけは新しい順。
/// タグがない曲（ジャンルのない曲など）は、どの組にも入れない。
pub fn groups(lib: &Library, by: GroupBy) -> Vec<Group> {
    // 大文字・小文字だけ違う名前は 1 つにまとめ、最初に見た書き方を使う。
    let mut map: HashMap<String, (String, Vec<usize>)> = HashMap::new();
    for (i, t) in lib.tracks.iter().enumerate() {
        for n in names_for(t, by) {
            map.entry(n.to_lowercase())
                .or_insert_with(|| (n.clone(), Vec::new()))
                .1
                .push(i);
        }
    }
    let mut out: Vec<Group> = map
        .into_values()
        .map(|(name, idx)| {
            let keys: BTreeSet<String> = idx.iter().map(|&i| album_key(&lib.tracks[i])).collect();
            Group {
                name,
                albums: keys.len(),
                tracks: idx.len(),
                duration_ms: idx.iter().map(|&i| lib.tracks[i].duration_ms).sum(),
                album_keys: keys.into_iter().collect(),
                track_indexes: idx,
            }
        })
        .collect();
    if by == GroupBy::Year {
        out.sort_by(|a, b| b.name.cmp(&a.name));
    } else {
        out.sort_by_key(|g| g.name.to_lowercase());
    }
    out
}

/// 曲の並べ方。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SongSort {
    #[default]
    Title,
    Artist,
    Album,
    Year,
    Duration,
    /// ライブラリに入った時刻。
    Added,
    Genre,
}

/// 曲の絞り込み。指定した項目すべてに合う曲だけ残す（空の項目は見ない）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SongFilter {
    /// 検索の文字。空白で区切った言葉が、曲名・アーティスト・アルバム・ジャンル・作曲者のどこかに全部あれば合う。
    pub text: Option<String>,
    /// `GroupBy` の組の名前で絞る（大文字・小文字は区別しない）。
    pub group: Option<(GroupBy, String)>,
    pub album: Option<String>,
    /// このフォルダの下（さらに下のフォルダも含む）。
    pub folder: Option<String>,
}

fn matches(t: &Track, f: &SongFilter) -> bool {
    if let Some(text) = f.text.as_deref().filter(|s| !s.trim().is_empty()) {
        let hay = [
            Some(title_of(t)),
            t.tags.artist.clone(),
            t.tags.album_artist.clone(),
            t.tags.album.clone(),
            t.extra.genre.clone(),
            t.extra.composer.clone(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
        if !text
            .split_whitespace()
            .all(|w| hay.contains(&w.to_lowercase()))
        {
            return false;
        }
    }
    if let Some((by, name)) = &f.group {
        let n = name.to_lowercase();
        if !names_for(t, *by).iter().any(|x| x.to_lowercase() == n) {
            return false;
        }
    }
    if let Some(a) = &f.album
        && album_key(t) != *a
    {
        return false;
    }
    if let Some(dir) = f.folder.as_deref().map(|d| d.trim_matches('/')) {
        let here = folder_of(t);
        if !dir.is_empty() && here != dir && !here.starts_with(&format!("{dir}/")) {
            return false;
        }
    }
    true
}

/// 絞り込んで並べた曲（添え字）。`desc` なら逆の順。同じ値の曲はアルバム・ディスク・曲番号の順。
pub fn songs(lib: &Library, filter: &SongFilter, sort: SongSort, desc: bool) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..lib.tracks.len())
        .filter(|&i| matches(&lib.tracks[i], filter))
        .collect();
    let in_album = |t: &Track| {
        (
            album_key(t).to_lowercase(),
            t.tags.disc.unwrap_or(1),
            t.tags.track.unwrap_or(u32::MAX),
            t.stem(),
        )
    };
    idx.sort_by(|&a, &b| {
        let (x, y) = (&lib.tracks[a], &lib.tracks[b]);
        let primary = match sort {
            SongSort::Title => title_of(x).to_lowercase().cmp(&title_of(y).to_lowercase()),
            SongSort::Artist => artist_of(x)
                .to_lowercase()
                .cmp(&artist_of(y).to_lowercase()),
            SongSort::Album => std::cmp::Ordering::Equal,
            SongSort::Year => year_of(x).cmp(&year_of(y)),
            SongSort::Duration => x.duration_ms.cmp(&y.duration_ms),
            SongSort::Added => added_of(x).cmp(&added_of(y)),
            SongSort::Genre => x
                .extra
                .genre
                .as_deref()
                .map(str::to_lowercase)
                .cmp(&y.extra.genre.as_deref().map(str::to_lowercase)),
        };
        let primary = if desc { primary.reverse() } else { primary };
        primary.then_with(|| in_album(x).cmp(&in_album(y)))
    });
    idx
}

/// 最近ライブラリに入った曲（新しい順に `limit` 曲まで）。
pub fn recent(lib: &Library, limit: usize) -> Vec<usize> {
    let mut v = songs(lib, &SongFilter::default(), SongSort::Added, true);
    v.truncate(limit);
    v
}

/// フォルダーの中身（1 段分）。
#[derive(Debug, Clone, Serialize)]
pub struct FolderView {
    /// このフォルダ（ライブラリからの相対パス、`/` 区切り。いちばん上は空）。
    pub path: String,
    /// すぐ下のフォルダと、その下（さらに下も含む）の曲の数。名前の順。
    pub folders: Vec<(String, usize)>,
    /// このフォルダにじかに入っている曲（添え字、ファイル名の順）。
    pub tracks: Vec<usize>,
}

/// フォルダーの見方で、`dir` の 1 段分を返す。
pub fn folder(lib: &Library, dir: &str) -> FolderView {
    let dir = dir.trim_matches('/').to_string();
    let prefix = if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    };
    let mut folders: BTreeMap<String, (String, usize)> = BTreeMap::new();
    let mut tracks = Vec::new();
    for (i, t) in lib.tracks.iter().enumerate() {
        let here = folder_of(t);
        if here == dir {
            tracks.push(i);
            continue;
        }
        let rest = if dir.is_empty() {
            Some(here.as_str())
        } else {
            here.strip_prefix(&prefix)
        };
        if let Some(name) = rest
            .and_then(|r| r.split('/').next())
            .filter(|n| !n.is_empty())
        {
            folders
                .entry(name.to_lowercase())
                .or_insert_with(|| (name.to_string(), 0))
                .1 += 1;
        }
    }
    tracks.sort_by_key(|&i| lib.tracks[i].rel_path.clone());
    FolderView {
        path: dir,
        folders: folders.into_values().collect(),
        tracks,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layout::LayoutTags;
    use crate::library::{AudioFormat, ExtraTags};
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn t(
        rel: &str,
        title: &str,
        artist: &str,
        album: &str,
        no: u32,
        genre: Option<&str>,
        year: Option<&str>,
        added: u64,
    ) -> Track {
        Track {
            path: PathBuf::from("C:/lib").join(rel),
            rel_path: PathBuf::from(rel),
            format: AudioFormat::Flac,
            size: 1000,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(added)),
            tags: LayoutTags {
                album_artist: Some(artist.split(';').next().unwrap().to_string()),
                artist: Some(artist.into()),
                album: Some(album.into()),
                title: Some(title.into()),
                track: Some(no),
                disc: None,
                compilation: false,
            },
            duration_ms: 200_000,
            sample_rate: Some(44_100),
            bit_depth: Some(16),
            channels: Some(2),
            tag_error: None,
            extra: ExtraTags {
                genre: genre.map(str::to_string),
                date: year.map(str::to_string),
                ..Default::default()
            },
            tags_repaired: false,
            key: None,
        }
    }

    pub(crate) fn lib() -> Library {
        Library {
            root: PathBuf::from("C:/lib"),
            tracks: vec![
                t(
                    "Aoi/Blue/01 Sea.flac",
                    "Sea",
                    "Aoi",
                    "Blue",
                    1,
                    Some("Pop"),
                    Some("2020-01-01"),
                    30,
                ),
                t(
                    "Aoi/Blue/02 Sky.flac",
                    "Sky",
                    "Aoi; Ren",
                    "Blue",
                    2,
                    Some("pop"),
                    Some("2020"),
                    10,
                ),
                t(
                    "Hikari/Night/01 Moon.flac",
                    "Moon",
                    "Hikari",
                    "Night",
                    1,
                    Some("Ambient"),
                    Some("2018"),
                    20,
                ),
                t("loose.flac", "Loose", "Kanna", "Single", 1, None, None, 40),
            ],
            errors: Vec::new(),
        }
    }

    #[test]
    fn groups_merge_case_and_split_multiple_names() {
        let l = lib();
        let artists = groups(&l, GroupBy::Artist);
        let names: Vec<&str> = artists.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Aoi", "Hikari", "Kanna", "Ren"]);
        assert_eq!(artists[0].tracks, 2);
        let genres = groups(&l, GroupBy::Genre);
        assert_eq!(genres.len(), 2);
        assert_eq!((genres[1].name.as_str(), genres[1].tracks), ("Pop", 2));
        let years = groups(&l, GroupBy::Year);
        assert_eq!(years[0].name, "2020");
    }

    #[test]
    fn songs_filter_and_sort() {
        let l = lib();
        let f = SongFilter {
            text: Some("blue s".into()),
            ..Default::default()
        };
        assert_eq!(songs(&l, &f, SongSort::Title, false), [0, 1]);
        assert_eq!(songs(&l, &f, SongSort::Title, true), [1, 0]);
        let by_genre = SongFilter {
            group: Some((GroupBy::Genre, "POP".into())),
            ..Default::default()
        };
        assert_eq!(songs(&l, &by_genre, SongSort::Album, false), [0, 1]);
        assert_eq!(recent(&l, 2), [3, 0]);
        let in_folder = SongFilter {
            folder: Some("Aoi".into()),
            ..Default::default()
        };
        assert_eq!(songs(&l, &in_folder, SongSort::Added, false), [1, 0]);
    }

    #[test]
    fn folder_lists_one_level() {
        let l = lib();
        let top = folder(&l, "");
        assert_eq!(
            top.folders,
            [("Aoi".to_string(), 2), ("Hikari".to_string(), 1)]
        );
        assert_eq!(top.tracks, [3]);
        let aoi = folder(&l, "Aoi");
        assert_eq!(aoi.folders, [("Blue".to_string(), 2)]);
        assert!(aoi.tracks.is_empty());
        assert_eq!(folder(&l, "Aoi/Blue/").tracks, [0, 1]);
    }
}
