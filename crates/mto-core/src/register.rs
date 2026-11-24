//! 機器を登録するときに、音楽フォルダの候補を探す（docs/device-registration.md）。
//!
//! - `Music` があれば、それを最初から選んでおく。
//! - なければ、曲が見つかった場所を最初から選んでおく。
//! - どこにも曲がなければ、最初から選んでおくものは置かない（利用者が選ぶ）。
//!
//! MTP は一覧に時間がかかるので、上から 3 階層までしか見ない。

use crate::library::AudioFormat;
use crate::storage::DeviceStorage;
use serde::Serialize;
use std::io;

/// 音楽フォルダの候補。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MusicDirCandidate {
    /// 保存領域のいちばん上からのパス（`/` 区切り。空ならいちばん上）。
    pub path: String,
    /// 見つかった曲の数（3 階層まで）。
    pub songs: usize,
    /// 最初から選んでおくか。
    pub preferred: bool,
}

/// 曲を探さないフォルダ（Android や機器のシステム用）。
fn skip_dir(name: &str) -> bool {
    name.starts_with('.')
        || [
            "Android",
            "DCIM",
            "Pictures",
            "Movies",
            "Download",
            "Documents",
            "System Volume Information",
            "LOST.DIR",
        ]
        .iter()
        .any(|s| s.eq_ignore_ascii_case(name))
}

fn is_audio(name: &str) -> bool {
    name.rsplit_once('.')
        .and_then(|(_, e)| AudioFormat::from_extension(e))
        .is_some()
}

/// `dir` の下 `depth` 階層までの曲の数。
fn count_songs(storage: &dyn DeviceStorage, dir: &[String], depth: usize) -> io::Result<usize> {
    let mut n = 0;
    for e in storage.list(dir)? {
        if e.is_dir {
            if depth > 1 && !skip_dir(&e.name) {
                let mut p = dir.to_vec();
                p.push(e.name);
                n += count_songs(storage, &p, depth - 1)?;
            }
        } else if is_audio(&e.name) {
            n += 1;
        }
    }
    Ok(n)
}

/// 音楽フォルダの候補を返す。最初から選ぶものは高々1つ。
pub fn music_dir_candidates(storage: &dyn DeviceStorage) -> io::Result<Vec<MusicDirCandidate>> {
    let top = storage.list(&[])?;
    let music = top
        .iter()
        .find(|e| e.is_dir && e.name.eq_ignore_ascii_case("Music"))
        .map(|e| e.name.clone());

    let mut out = Vec::new();
    if let Some(name) = &music {
        out.push(MusicDirCandidate {
            songs: count_songs(storage, std::slice::from_ref(name), 3)?,
            path: name.clone(),
            preferred: true,
        });
    }

    // Music の外にある曲（いちばん上の曲と、ほかのフォルダの中の曲）。
    let mut outside = top
        .iter()
        .filter(|e| !e.is_dir && is_audio(&e.name))
        .count();
    for e in top
        .iter()
        .filter(|e| e.is_dir && Some(&e.name) != music.as_ref() && !skip_dir(&e.name))
    {
        outside += count_songs(storage, std::slice::from_ref(&e.name), 3)?;
    }
    if outside > 0 {
        out.push(MusicDirCandidate {
            path: String::new(),
            songs: outside,
            preferred: music.is_none(),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::memory::MemoryStorage;
    use crate::storage::split_path;

    fn put(s: &MemoryStorage, p: &str) {
        let p = split_path(p);
        s.create_dir_all(&p[..p.len() - 1]).unwrap();
        s.write_bytes(&p, b"x").unwrap();
    }

    #[test]
    fn music_folder_is_preferred() {
        let s = MemoryStorage::new();
        put(&s, "Music/A/B/01.flac");
        put(&s, "Download/x.mp3");
        let c = music_dir_candidates(&s).unwrap();
        assert_eq!(
            c,
            [MusicDirCandidate {
                path: "Music".into(),
                songs: 1,
                preferred: true
            }]
        );
    }

    #[test]
    fn songs_at_the_top_are_preferred_without_music() {
        // 今の DAP と同じ形: いちばん上に Various Artists。
        let s = MemoryStorage::new();
        put(&s, "Various Artists/Hits/01.flac");
        put(&s, "Various Artists/Hits/02.flac");
        put(&s, "System Volume Information/x.mp3");
        let c = music_dir_candidates(&s).unwrap();
        assert_eq!(
            c,
            [MusicDirCandidate {
                path: "".into(),
                songs: 2,
                preferred: true
            }]
        );
    }

    #[test]
    fn empty_device_has_no_preference() {
        let s = MemoryStorage::new();
        put(&s, "DCIM/photo.jpg");
        assert!(music_dir_candidates(&s).unwrap().is_empty());
    }

    #[test]
    fn both_are_offered() {
        let s = MemoryStorage::new();
        put(&s, "Music/01.mp3");
        put(&s, "Songs/02.mp3");
        let c = music_dir_candidates(&s).unwrap();
        assert_eq!(c.len(), 2);
        assert!(c[0].preferred && !c[1].preferred);
    }
}
