//! 曲とアルバムの MTO ID と、その対応表（`identity.json`）。docs/identity.md の実装。
//!
//! ライブラリを読み直すたびに `reconcile` で、読んだ曲とアルバムを対応表の MTO ID に結び付ける。
//! 場所や名前が変わっても、手がかり（`audio_key` の値、MusicBrainz のリリースの ID、Disc ID）で
//! 同じ曲・同じアルバムを見つける。記録（プレイリストなど）は MTO ID で曲とアルバムを指す。

use crate::library::{Library, Track};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

const VERSION: u32 = 1;

/// 対応表の曲。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackRec {
    /// これまでに結び付いた手がかり。
    pub keys: Vec<String>,
    /// 最後に見つけた場所（ライブラリからの相対パス、`/` 区切り）。
    pub path: String,
    /// 入っているアルバムの MTO ID。
    pub album: Option<String>,
}

/// 対応表のアルバム。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlbumRec {
    pub keys: Vec<String>,
    /// 最後に見たときの「アルバムアーティスト/アルバム」（`library::album_key`）。表示のためだけ。
    pub name: String,
}

/// `identity.json` の中身。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IdentityMap {
    pub version: u32,
    pub tracks: BTreeMap<String, TrackRec>,
    pub albums: BTreeMap<String, AlbumRec>,
    /// 同じものだと分かって寄せた MTO ID → 寄せた先。
    pub merged: BTreeMap<String, String>,
}

/// `reconcile` の結果。
#[derive(Debug, Default)]
pub struct Resolved {
    /// 曲ごとの MTO ID（`Library::tracks` と同じ並び）。
    pub track_ids: Vec<String>,
    /// アルバム（`library::album_key`）→ MTO ID。
    pub album_ids: HashMap<String, String>,
    /// 新しく MTO ID を付けた曲（`Library::tracks` の添え字）。
    pub new_tracks: Vec<usize>,
    /// 場所が変わった曲（前の場所 → 今の場所）。
    pub moved: Vec<(String, String)>,
    /// 名前が変わったアルバム（前の名前 → 今の名前）。
    pub renamed: Vec<(String, String)>,
}

impl Resolved {
    /// 今の場所 → MTO ID。
    pub fn id_of_path(&self, lib: &Library) -> HashMap<String, String> {
        lib.tracks
            .iter()
            .zip(&self.track_ids)
            .map(|(t, id)| (crate::browse::track_id(t), id.clone()))
            .collect()
    }
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

impl IdentityMap {
    pub fn default_path() -> PathBuf {
        crate::settings::Settings::default_path().with_file_name("identity.json")
    }

    /// 読む。なければ空。壊れていれば、控え（`.bak`）を読む。
    pub fn load_from(path: &Path) -> Self {
        let read =
            |p: &Path| -> Option<Self> { serde_json::from_slice(&std::fs::read(p).ok()?).ok() };
        read(path)
            .or_else(|| read(&path.with_extension("json.bak")))
            .unwrap_or_default()
    }

    /// 書く。前の中身は控え（`.bak`）に残す。
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut me = self.clone();
        me.version = VERSION;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(&me).map_err(io::Error::other)?,
        )?;
        if path.exists() {
            let _ = std::fs::copy(path, path.with_extension("json.bak"));
        }
        std::fs::rename(&tmp, path)
    }

    /// 寄せた先までたどった MTO ID。
    pub fn canonical<'a>(&'a self, id: &'a str) -> &'a str {
        let mut id = id;
        for _ in 0..16 {
            match self.merged.get(id) {
                Some(next) => id = next,
                None => break,
            }
        }
        id
    }

    /// 読んだライブラリを対応表に結び付け、対応表を新しくする。
    /// `disc_id` は、曲名の分からない CD のアルバムの Disc ID を求める（曲順に並べた曲を渡す）。
    pub fn reconcile(
        &mut self,
        lib: &Library,
        disc_id: impl Fn(&[&Track]) -> Option<String>,
    ) -> Resolved {
        let n = lib.tracks.len();
        let paths: Vec<String> = lib.tracks.iter().map(crate::browse::track_id).collect();
        let mut owner: Vec<Option<String>> = vec![None; n];
        let mut taken: HashSet<String> = HashSet::new();
        let by_path: HashMap<&str, usize> = paths
            .iter()
            .enumerate()
            .map(|(i, p)| (p.as_str(), i))
            .collect();
        let mut by_key: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, t) in lib.tracks.iter().enumerate() {
            if let Some(k) = &t.key {
                by_key.entry(k.as_str()).or_default().push(i);
            }
        }
        let has_key = |rec: &TrackRec, i: usize| {
            lib.tracks[i]
                .key
                .as_ref()
                .is_some_and(|k| rec.keys.iter().any(|x| x == k))
        };

        // 1 同じ場所に、同じ手がかりの曲がある（手がかりを求められない曲は、場所だけで）。
        for (id, rec) in &self.tracks {
            if let Some(&i) = by_path.get(rec.path.as_str())
                && owner[i].is_none()
                && (has_key(rec, i) || lib.tracks[i].key.is_none())
            {
                owner[i] = Some(id.clone());
                taken.insert(id.clone());
            }
        }
        // 2 場所が変わった：同じ手がかりの曲を探す。2 つ以上なら、名前がいちばん近いもの。
        for (id, rec) in &self.tracks {
            if taken.contains(id) {
                continue;
            }
            let mut cands: Vec<usize> = rec
                .keys
                .iter()
                .filter_map(|k| by_key.get(k.as_str()))
                .flatten()
                .copied()
                .filter(|&i| owner[i].is_none())
                .collect();
            cands.sort_unstable();
            cands.dedup();
            if let Some(&i) = cands
                .iter()
                .max_by_key(|&&i| (similarity(&rec.path, &paths[i]), std::cmp::Reverse(i)))
            {
                owner[i] = Some(id.clone());
                taken.insert(id.clone());
            }
        }
        // 3 同じ場所にあるが、音声が変わった（取り込み直しなど）。その手がかりを持つ記録がほかになければ同じ曲。
        let known_keys: HashSet<&str> = self
            .tracks
            .values()
            .flat_map(|r| r.keys.iter().map(String::as_str))
            .collect();
        for (id, rec) in &self.tracks {
            if taken.contains(id) {
                continue;
            }
            if let Some(&i) = by_path.get(rec.path.as_str())
                && owner[i].is_none()
                && lib.tracks[i]
                    .key
                    .as_deref()
                    .is_none_or(|k| !known_keys.contains(k))
            {
                owner[i] = Some(id.clone());
                taken.insert(id.clone());
            }
        }

        let mut out = Resolved::default();
        let old_album: HashMap<String, Option<String>> = self
            .tracks
            .iter()
            .map(|(id, r)| (id.clone(), r.album.clone()))
            .collect();
        for i in 0..n {
            let id = match owner[i].take() {
                Some(id) => id,
                None => {
                    out.new_tracks.push(i);
                    new_id()
                }
            };
            let rec = self.tracks.entry(id.clone()).or_default();
            if !rec.path.is_empty() && rec.path != paths[i] {
                out.moved.push((rec.path.clone(), paths[i].clone()));
            }
            rec.path = paths[i].clone();
            if let Some(k) = &lib.tracks[i].key
                && !rec.keys.contains(k)
            {
                rec.keys.push(k.clone());
            }
            out.track_ids.push(id);
        }

        // アルバム。
        let albums = lib.albums();
        let mut album_taken: HashSet<String> = HashSet::new();
        let mut by_album_key: HashMap<&str, &str> = HashMap::new();
        for (id, a) in &self.albums {
            for k in &a.keys {
                by_album_key.insert(k.as_str(), id.as_str());
            }
        }
        let mut assigned: Vec<(String, String, Vec<String>)> = Vec::new();
        // 手がかりの強い順（リリースの ID、Disc ID）に決めるため、先に手がかりを求める。
        let mut groups: Vec<(&crate::library::AlbumInfo, Vec<String>)> = albums
            .iter()
            .map(|a| {
                let mut idx = a.track_indexes.clone();
                idx.sort_by_key(|&i| {
                    let t = &lib.tracks[i];
                    (
                        t.tags.disc.unwrap_or(1),
                        t.tags.track.unwrap_or(u32::MAX),
                        paths[i].to_lowercase(),
                    )
                });
                let tracks: Vec<&Track> = idx.iter().map(|&i| &lib.tracks[i]).collect();
                (a, album_keys(&tracks, &out.track_ids, &idx, &disc_id))
            })
            .collect();
        groups.sort_by_key(|(_, keys)| !keys.iter().any(|k| !k.starts_with("tracks:")));
        for (a, keys) in groups {
            let by_keys = keys
                .iter()
                .filter_map(|k| by_album_key.get(k.as_str()))
                .find(|id| !album_taken.contains(**id))
                .map(|s| s.to_string());
            let id = by_keys.or_else(|| {
                // 曲の半分以上が、前に同じアルバムに入っていた。
                let mut votes: HashMap<&str, usize> = HashMap::new();
                for &i in &a.track_indexes {
                    if let Some(Some(al)) = old_album.get(&out.track_ids[i]) {
                        *votes.entry(al.as_str()).or_default() += 1;
                    }
                }
                votes
                    .into_iter()
                    .filter(|(id, v)| v * 2 >= a.track_indexes.len() && !album_taken.contains(*id))
                    .max_by_key(|(id, v)| (*v, std::cmp::Reverse(*id)))
                    .map(|(id, _)| id.to_string())
            });
            let id = id.unwrap_or_else(new_id);
            album_taken.insert(id.clone());
            assigned.push((id, a.key.clone(), keys));
            for &i in &a.track_indexes {
                if let Some(r) = self.tracks.get_mut(&out.track_ids[i]) {
                    r.album = assigned.last().map(|x| x.0.clone());
                }
            }
        }
        for (id, name, keys) in assigned {
            let rec = self.albums.entry(id.clone()).or_default();
            if !rec.name.is_empty() && rec.name != name {
                out.renamed.push((rec.name.clone(), name.clone()));
            }
            rec.name = name.clone();
            // 曲の組み合わせの手がかりは曲を足すと変わるので、今のものだけにする。
            rec.keys.retain(|k| !k.starts_with("tracks:"));
            for k in keys {
                if !rec.keys.contains(&k) {
                    rec.keys.push(k);
                }
            }
            out.album_ids.insert(name, id);
        }
        out
    }
}

/// アルバムの手がかり：リリースの ID、Disc ID、曲の組み合わせ。`tracks` は曲順に並べたもの。
fn album_keys(
    tracks: &[&Track],
    ids: &[String],
    idx: &[usize],
    disc_id: &impl Fn(&[&Track]) -> Option<String>,
) -> Vec<String> {
    let mut keys = Vec::new();
    // いちばん多くの曲に付いているリリースの ID。
    let mut count: HashMap<&str, usize> = HashMap::new();
    for t in tracks {
        if let Some(r) = &t.extra.mb_release {
            *count.entry(r.as_str()).or_default() += 1;
        }
    }
    if let Some((r, _)) = count
        .into_iter()
        .max_by_key(|(r, c)| (*c, std::cmp::Reverse(*r)))
    {
        keys.push(format!("mb-release:{r}"));
    }
    if let Some(d) = disc_id(tracks) {
        keys.push(format!("discid:{d}"));
    }
    let mut parts: Vec<&str> = tracks
        .iter()
        .zip(idx)
        .map(|(t, &i)| t.key.as_deref().unwrap_or(ids[i].as_str()))
        .collect();
    parts.sort_unstable();
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update(b"\n");
    }
    let d: [u8; 32] = h.finalize().into();
    keys.push(format!(
        "tracks:{}",
        d.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ));
    keys
}

/// 2 つの相対パスの近さ（後ろから同じ部分の長さ、そのあと前から同じ部分の長さ）。
fn similarity(a: &str, b: &str) -> (usize, usize) {
    let back = a
        .chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let front = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    (back, front)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutTags;
    use crate::library::{AudioFormat, ExtraTags};

    fn track(rel: &str, artist: &str, album: &str, n: u32, key: &str) -> Track {
        Track {
            path: PathBuf::from("C:/m").join(rel),
            rel_path: PathBuf::from(rel),
            format: AudioFormat::Flac,
            size: 1,
            modified: None,
            tags: LayoutTags {
                album_artist: Some(artist.into()),
                album: Some(album.into()),
                title: Some(format!("T{n}")),
                track: Some(n),
                ..Default::default()
            },
            duration_ms: 1000,
            sample_rate: None,
            bit_depth: None,
            channels: None,
            tag_error: None,
            extra: ExtraTags::default(),
            tags_repaired: false,
            key: Some(key.into()),
        }
    }

    fn lib(tracks: Vec<Track>) -> Library {
        Library {
            root: PathBuf::from("C:/m"),
            tracks,
            errors: Vec::new(),
        }
    }

    fn base() -> Vec<Track> {
        vec![
            track("Hikari/Dawn/01 A.flac", "Hikari", "Dawn", 1, "k1"),
            track("Hikari/Dawn/02 B.flac", "Hikari", "Dawn", 2, "k2"),
            track("Mio/Blue/01 C.flac", "Mio", "Blue", 1, "k3"),
        ]
    }

    #[test]
    fn same_library_keeps_ids() {
        let mut m = IdentityMap::default();
        let a = m.reconcile(&lib(base()), |_| None);
        assert_eq!(a.new_tracks.len(), 3);
        let b = m.reconcile(&lib(base()), |_| None);
        assert_eq!(a.track_ids, b.track_ids);
        assert!(b.new_tracks.is_empty() && b.moved.is_empty() && b.renamed.is_empty());
        assert_eq!(a.album_ids, b.album_ids);
    }

    #[test]
    fn folder_rename_is_a_move() {
        let mut m = IdentityMap::default();
        let a = m.reconcile(&lib(base()), |_| None);
        let mut t = base();
        t[0] = track("Hikari/Dawn (2021)/01 A.flac", "Hikari", "Dawn", 1, "k1");
        t[1] = track("Hikari/Dawn (2021)/02 B.flac", "Hikari", "Dawn", 2, "k2");
        let b = m.reconcile(&lib(t), |_| None);
        assert!(b.new_tracks.is_empty());
        assert_eq!(a.track_ids, b.track_ids);
        assert_eq!(b.moved.len(), 2);
        assert_eq!(a.album_ids["Hikari/Dawn"], b.album_ids["Hikari/Dawn"]);
    }

    #[test]
    fn album_tag_rename_keeps_the_album() {
        let mut m = IdentityMap::default();
        let a = m.reconcile(&lib(base()), |_| None);
        let mut t = base();
        t[0].tags.album = Some("Dawn (Remaster)".into());
        t[1].tags.album = Some("Dawn (Remaster)".into());
        let b = m.reconcile(&lib(t), |_| None);
        assert_eq!(a.track_ids, b.track_ids);
        assert_eq!(
            a.album_ids["Hikari/Dawn"],
            b.album_ids["Hikari/Dawn (Remaster)"]
        );
        assert_eq!(
            b.renamed,
            vec![(
                "Hikari/Dawn".to_string(),
                "Hikari/Dawn (Remaster)".to_string()
            )]
        );
    }

    #[test]
    fn release_id_finds_the_album_after_it_changes_completely() {
        let mut m = IdentityMap::default();
        let mut t = base();
        t[2].extra.mb_release = Some("r-blue".into());
        let a = m.reconcile(&lib(t.clone()), |_| None);
        // 曲を取り込み直して（手がかりが変わって）、名前も変えた。
        t[2] = track("Mio/Blue Deluxe/01 C.flac", "Mio", "Blue Deluxe", 1, "k9");
        t[2].extra.mb_release = Some("r-blue".into());
        let b = m.reconcile(&lib(t), |_| None);
        assert_eq!(a.album_ids["Mio/Blue"], b.album_ids["Mio/Blue Deluxe"]);
    }

    #[test]
    fn disc_id_then_release_id_stays_one_album() {
        let mut m = IdentityMap::default();
        let unknown = vec![
            track(
                "Unknown Artist/Audio CD X/01 Track 01.flac",
                "Unknown Artist",
                "Audio CD X",
                1,
                "k1",
            ),
            track(
                "Unknown Artist/Audio CD X/02 Track 02.flac",
                "Unknown Artist",
                "Audio CD X",
                2,
                "k2",
            ),
        ];
        let disc = |ts: &[&Track]| {
            ts[0]
                .tags
                .album
                .as_deref()
                .filter(|a| a.starts_with("Audio CD"))
                .map(|_| "D1".to_string())
        };
        let a = m.reconcile(&lib(unknown), disc);
        // MusicBrainz の情報を当てはめて、タグと場所を変えた。
        let mut named = vec![
            track(
                "Blue Journey/Dawn Song/01 X.flac",
                "Blue Journey",
                "Dawn Song",
                1,
                "k1",
            ),
            track(
                "Blue Journey/Dawn Song/02 Y.flac",
                "Blue Journey",
                "Dawn Song",
                2,
                "k2",
            ),
        ];
        for t in &mut named {
            t.extra.mb_release = Some("r1".into());
        }
        let b = m.reconcile(&lib(named), disc);
        assert_eq!(a.track_ids, b.track_ids);
        let id = &b.album_ids["Blue Journey/Dawn Song"];
        assert_eq!(&a.album_ids["Unknown Artist/Audio CD X"], id);
        let keys = &m.albums[id].keys;
        assert!(
            keys.contains(&"discid:D1".to_string()) && keys.contains(&"mb-release:r1".to_string()),
            "{keys:?}"
        );
    }

    #[test]
    fn duplicates_and_new_files() {
        let mut m = IdentityMap::default();
        let a = m.reconcile(&lib(base()), |_| None);
        let mut t = base();
        // 同じ音声のコピーを別の場所に置き、新しい曲も足した。
        t.push(track("Copy/Dawn/01 A.flac", "Hikari", "Dawn", 1, "k1"));
        t.push(track("Mio/Blue/02 D.flac", "Mio", "Blue", 2, "k4"));
        let b = m.reconcile(&lib(t), |_| None);
        assert_eq!(&b.track_ids[..3], &a.track_ids[..]);
        assert_eq!(b.new_tracks, vec![3, 4]);
        assert!(b.moved.is_empty());
    }

    #[test]
    fn re_ripped_file_at_the_same_place_keeps_its_id() {
        let mut m = IdentityMap::default();
        let a = m.reconcile(&lib(base()), |_| None);
        let mut t = base();
        t[2].key = Some("k3-new".into());
        let b = m.reconcile(&lib(t), |_| None);
        assert_eq!(a.track_ids, b.track_ids);
        assert!(b.new_tracks.is_empty());
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("mto-id-{}", uuid::Uuid::new_v4()));
        let p = dir.join("identity.json");
        let mut m = IdentityMap::default();
        m.reconcile(&lib(base()), |_| None);
        m.save_to(&p).unwrap();
        let back = IdentityMap::load_from(&p);
        assert_eq!(back.tracks, m.tracks);
        // 壊れたら控えを読む。
        m.save_to(&p).unwrap();
        std::fs::write(&p, b"{").unwrap();
        assert_eq!(IdentityMap::load_from(&p).tracks, m.tracks);
    }
}
