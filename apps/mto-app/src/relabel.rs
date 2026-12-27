//! アルバムの情報を MusicBrainz の候補で直す（アルバムの情報の「MusicBrainz で照合」）。
//!
//! 選んだ候補のタグをファイルに書き、標準の並べ方（`アルバムアーティスト/アルバム/01 曲名`）へ
//! ファイルを移す。移す先は、適用する前に画面に出す。
//! 移したあとの記録（プレイリスト、差し替えたジャケット、機器の「同期するアルバム」）は、
//! 読み直したときに MTO ID でたどって付け替える（main.rs の `follow_moves`）。

use crate::newsongs::{ReviewFile, disc_candidates, order, review_files};
use crate::{AppState, Res, blocking, ensure_library, err};
use mto_core::layout::{self, LayoutOptions, LayoutTags, UNKNOWN_ARTIST};
use mto_core::library::{self, AlbumInfo, Library};
use mto_core::musicbrainz::{self, AlbumCandidate};
use mto_core::overrides::Overrides;
use mto_core::props;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::State;

/// 候補と、適用したときのアルバムのフォルダー。
#[derive(Serialize)]
pub struct MatchCandidate {
    #[serde(flatten)]
    c: AlbumCandidate,
    folder: String,
}

#[derive(Serialize)]
pub struct AlbumMatch {
    files: Vec<ReviewFile>,
    candidates: Vec<MatchCandidate>,
    /// MusicBrainz に問い合わせられなかったとき。曲の一覧は出せるので、失敗にはしない。
    lookup_error: Option<String>,
}

/// アルバムの曲を、曲順に。
fn album_tracks<'a>(
    lib: &'a Library,
    albums: &[AlbumInfo],
    key: &str,
) -> Res<Vec<&'a library::Track>> {
    let a = albums.iter().find(|a| a.key == key).ok_or(mto_core::msg!(
        "アルバムが見つかりません",
        "Album not found"
    ))?;
    let mut ts: Vec<&library::Track> = a.track_indexes.iter().map(|&i| &lib.tracks[i]).collect();
    ts.sort_by_key(|t| order(t));
    Ok(ts)
}

/// 曲が入っているライブラリのフォルダー（追加したフォルダーも含めて、いちばん深いもの）。
fn root_of(roots: &[PathBuf], path: &Path) -> PathBuf {
    roots
        .iter()
        .filter(|r| path.starts_with(r))
        .max_by_key(|r| r.components().count())
        .cloned()
        .unwrap_or_else(|| path.parent().unwrap_or(path).to_path_buf())
}

fn library_roots(state: &AppState) -> Vec<PathBuf> {
    let s = state.snapshot();
    s.library
        .iter()
        .chain(s.library_extra.iter())
        .map(PathBuf::from)
        .collect()
}

/// 候補を当てはめたときの、曲ごとの移す先。曲は並び順に組み合わせる。
fn plan(root: &Path, tracks: &[&library::Track], c: &AlbumCandidate) -> Vec<PathBuf> {
    let paths: Vec<&Path> = tracks.iter().map(|t| t.path.as_path()).collect();
    plan_paths(root, &paths, c)
}

fn plan_paths(root: &Path, paths: &[&Path], c: &AlbumCandidate) -> Vec<PathBuf> {
    let multi = c.tracks.iter().any(|t| t.disc > 1);
    paths
        .iter()
        .zip(&c.tracks)
        .map(|(path, ct)| {
            let tags = LayoutTags {
                album_artist: Some(c.artist.clone()),
                artist: Some(ct.artist.clone()),
                album: Some(c.title.clone()),
                title: Some(ct.title.clone()),
                track: Some(ct.number),
                disc: Some(ct.disc),
                compilation: false,
            };
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let ext = path.extension().unwrap_or_default().to_string_lossy();
            layout::device_path(&tags, &stem, &ext, multi, &LayoutOptions::default())
                .iter()
                .fold(root.to_path_buf(), |p, s| p.join(s))
        })
        .collect()
}

/// Windows では大文字と小文字を区別しない。
fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// MusicBrainz の候補と、アルバムの曲。`query` があればその語で探す。
#[tauri::command]
pub async fn album_match(
    state: State<'_, AppState>,
    key: String,
    query: Option<String>,
) -> Res<AlbumMatch> {
    let (lib, albums) = ensure_library(&state, false).await?;
    let roots = library_roots(&state);
    let cddb_url = state
        .snapshot()
        .cd
        .cddb_url
        .as_deref()
        .and_then(|u| mto_core::cddb::normalize_url(u).ok().flatten());
    blocking(move || {
        let tracks = album_tracks(&lib, &albums, &key)?;
        let (title, artist) = albums
            .iter()
            .find(|a| a.key == key)
            .map(|a| (a.title.clone(), a.artist.clone()))
            .unwrap_or_default();
        let root = root_of(&roots, &tracks[0].path);
        let query = query.filter(|q| !q.trim().is_empty());
        let found = match &query {
            // 曲名の分からないまま取り込んだ盤は、まず Disc ID で。
            None => disc_candidates(&tracks, cddb_url.as_deref())
                .map(|r| r.map(|v| v.into_iter().map(|(_, c)| c).collect::<Vec<_>>())),
            Some(_) => None,
        };
        let found = match found {
            Some(r) => r,
            None => {
                let typed = query.is_some();
                let q = query.unwrap_or(title);
                // 自分で入れた語で探すときと、アーティストが分からないときは、アーティストで絞らない。
                let artist = (!typed && !artist.trim().is_empty() && artist != UNKNOWN_ARTIST)
                    .then_some(artist);
                musicbrainz::search_albums(&q, artist.as_deref(), Some(tracks.len()), 3)
            }
        };
        let (candidates, lookup_error) = match found {
            Ok(v) => (v, None),
            Err(e) => (Vec::new(), Some(e.to_string())),
        };
        Ok(AlbumMatch {
            files: review_files(&tracks),
            candidates: candidates
                .into_iter()
                .take(5)
                .map(|c| {
                    let folder = plan(&root, &tracks, &c)
                        .first()
                        .and_then(|p| p.parent())
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    MatchCandidate { c, folder }
                })
                .collect(),
            lookup_error,
        })
    })
    .await
}

/// 候補をアルバムに当てはめる：タグを書き、ファイルを移し、ジャケットを候補のものにする。
#[tauri::command]
pub async fn album_apply(state: State<'_, AppState>, key: String, release_id: String) -> Res<()> {
    if state.syncing.load(Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "同期中はタグを書き換えられません",
            "Can’t edit tags while syncing"
        ));
    }
    let (lib, albums) = ensure_library(&state, false).await?;
    let roots = library_roots(&state);
    let covers = state.covers.clone();
    let cddb_url = state
        .snapshot()
        .cd
        .cddb_url
        .as_deref()
        .and_then(|u| mto_core::cddb::normalize_url(u).ok().flatten());
    blocking(move || {
        let tracks = album_tracks(&lib, &albums, &key)?;
        if !tracks.iter().all(|t| props::editable(t.format)) {
            return Err(mto_core::msg!(
                "WAV と AIFF のタグは書き換えられません",
                "WAV and AIFF tags can’t be changed"
            ));
        }
        // Disc ID で見つけた盤は、2 枚組でもこの CD にあたる 1 枚の曲を当てはめる。
        let by_disc = disc_candidates(&tracks, cddb_url.as_deref())
            .and_then(Result::ok)
            .and_then(|cs| cs.into_iter().find(|(_, c)| c.release_id == release_id));
        let c = match by_disc {
            Some((_, c)) => c,
            None if mto_core::cddb::is_cddb_id(&release_id) => {
                let url = cddb_url.as_deref().ok_or(mto_core::msg!(
                    "CDDB サーバーの URL が設定されていません",
                    "CDDB server URL is not set"
                ))?;
                mto_core::cddb::release_candidate(url, &release_id).map_err(err)?
            }
            None => musicbrainz::release_candidate(&release_id).map_err(err)?,
        };
        apply(&tracks, &c, &roots, covers.as_deref())
    })
    .await
}

/// 候補のタグを書き、ファイルを標準の並べ方へ移す。`c.release_id` が空なら（貼り付けた曲名）、
/// MusicBrainz の ID とジャケットは触らない。
fn apply(
    tracks: &[&library::Track],
    c: &AlbumCandidate,
    roots: &[PathBuf],
    covers: Option<&mto_core::covers::CoverCache>,
) -> Res<()> {
    {
        if c.tracks.len() != tracks.len() {
            return Err(mto_core::msg!(
                "曲数が合いません（{} 曲 / {} 曲）",
                "The number of songs doesn’t match ({} / {})",
                tracks.len(),
                c.tracks.len()
            ));
        }
        let root = root_of(roots, &tracks[0].path);
        let dests = plan(&root, tracks, c);

        // 先に、移す先にほかのファイルがないかを確かめる（途中で止まらないように）。
        let mut seen = HashSet::new();
        for (t, d) in tracks.iter().zip(&dests) {
            if !seen.insert(d.to_string_lossy().to_lowercase()) {
                return Err(mto_core::msg!(
                    "移す先の名前が重なります: {}",
                    "Two songs would get the same name: {}",
                    d.display()
                ));
            }
            let ours = tracks.iter().any(|x| same_path(&x.path, d));
            if d.exists() && !ours && !same_path(&t.path, d) {
                return Err(mto_core::msg!(
                    "同じ名前のファイルがあります: {}",
                    "A file with the same name exists: {}",
                    d.display()
                ));
            }
        }

        // タグを書く。
        let per_disc = |disc: u32| c.tracks.iter().filter(|x| x.disc == disc).count();
        for (t, ct) in tracks.iter().zip(&c.tracks) {
            let mut ch = BTreeMap::new();
            ch.insert("title".to_string(), ct.title.clone());
            ch.insert("artist".to_string(), ct.artist.clone());
            ch.insert("album".to_string(), c.title.clone());
            ch.insert("album_artist".to_string(), c.artist.clone());
            ch.insert("track".to_string(), ct.number.to_string());
            ch.insert("track_total".to_string(), per_disc(ct.disc).to_string());
            ch.insert("disc".to_string(), ct.disc.to_string());
            if !c.release_id.is_empty() && !mto_core::cddb::is_cddb_id(&c.release_id) {
                ch.insert("mb_release".to_string(), c.release_id.clone());
            }
            if let Some(d) = &c.date {
                ch.insert("date".to_string(), d.clone());
            }
            props::write(&t.path, &ch).map_err(|e| format!("{}: {e}", t.path.display()))?;
        }

        // ファイルを移す。曲どうしで名前を入れ替えることがあるので、いったん仮の名前にしてから移す。
        let moving: Vec<(PathBuf, &PathBuf)> = tracks
            .iter()
            .zip(&dests)
            .filter(|(t, d)| t.path != **d)
            .map(|(t, d)| (t.path.clone(), d))
            .collect();
        let mut temps = Vec::new();
        for (i, (from, _)) in moving.iter().enumerate() {
            let tmp = from.with_file_name(format!(".mto-move-{i}.tmp"));
            std::fs::rename(from, &tmp).map_err(|e| format!("{}: {e}", from.display()))?;
            temps.push(tmp);
        }
        for (tmp, (_, to)) in temps.iter().zip(&moving) {
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir).map_err(err)?;
            }
            std::fs::rename(tmp, to).map_err(|e| format!("{}: {e}", to.display()))?;
        }

        // 曲のほかに残ったファイル（ジャケットの画像など）も一緒に移し、空になったフォルダーを消す。
        let old_dir = tracks[0].path.parent().map(Path::to_path_buf);
        let new_dir = dests[0].parent().map(Path::to_path_buf);
        if let (Some(old), Some(new)) = (&old_dir, &new_dir)
            && !same_path(old, new)
        {
            if let Ok(rd) = std::fs::read_dir(old) {
                for e in rd.flatten() {
                    let p = e.path();
                    let to = new.join(e.file_name());
                    if p.is_file() && !to.exists() {
                        let _ = std::fs::rename(&p, &to);
                    }
                }
            }
            if std::fs::remove_dir(old).is_ok()
                && let Some(parent) = old.parent()
                && !roots.iter().any(|r| same_path(r, parent))
            {
                let _ = std::fs::remove_dir(parent);
            }
            if let Some(cv) = covers
                && let Err(e) = cv.move_custom(old, new)
            {
                eprintln!("ジャケットを付け替えられません: {e}");
            }
        }

        // ジャケットを候補のものにする。
        if let (Some(cv), Some(dir)) = (covers, &new_dir)
            && !c.release_id.is_empty()
            && let Some(img) = musicbrainz::front_cover(&c.release_id)
            && let Err(e) = cv.set_custom(dir, &img)
        {
            eprintln!("ジャケットを保存できません: {e}");
        }

        // アプリの中だけの情報は、ファイルに書いたので要らない。
        let ov_path = Overrides::default_path();
        let mut ov = Overrides::load_from(&ov_path);
        let before = ov.tracks.len();
        for t in tracks {
            ov.tracks.remove(t.path.to_string_lossy().as_ref());
        }
        if ov.tracks.len() != before {
            ov.save_to(&ov_path).map_err(err)?;
        }
        Ok(())
    }
}

/// 貼り付けた曲名でつくる候補。曲番号とディスクは、今のタグ（なければ並び順）のまま。
fn pasted(
    tracks: &[&library::Track],
    title: &str,
    artist: &str,
    titles: &[String],
) -> AlbumCandidate {
    AlbumCandidate {
        release_id: String::new(),
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        date: None,
        country: None,
        track_count: titles.len() as u32,
        tracks: tracks
            .iter()
            .zip(titles)
            .enumerate()
            .map(|(i, (t, name))| musicbrainz::CandidateTrack {
                disc: t.tags.disc.unwrap_or(1),
                number: t.tags.track.unwrap_or(i as u32 + 1),
                title: name.trim().to_string(),
                artist: artist.trim().to_string(),
                length_ms: None,
            })
            .collect(),
    }
}

/// 貼り付けた曲名の見本：アルバムの曲と、当てはめたときのフォルダー。
#[derive(Serialize)]
pub struct PastePlan {
    files: Vec<ReviewFile>,
    folder: String,
}

#[tauri::command]
pub async fn album_paste_plan(
    state: State<'_, AppState>,
    key: String,
    title: String,
    artist: String,
    titles: Vec<String>,
) -> Res<PastePlan> {
    let (lib, albums) = ensure_library(&state, false).await?;
    let roots = library_roots(&state);
    blocking(move || {
        let tracks = album_tracks(&lib, &albums, &key)?;
        let root = root_of(&roots, &tracks[0].path);
        let folder = if titles.is_empty() || title.trim().is_empty() || artist.trim().is_empty() {
            String::new()
        } else {
            plan(&root, &tracks, &pasted(&tracks, &title, &artist, &titles))
                .first()
                .and_then(|p| p.parent())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        Ok(PastePlan {
            files: review_files(&tracks),
            folder,
        })
    })
    .await
}

/// 貼り付けた曲名を当てはめる：アルバム名・アーティスト・曲名をタグに書き、ファイルを移す。
#[tauri::command]
pub async fn album_paste_apply(
    state: State<'_, AppState>,
    key: String,
    title: String,
    artist: String,
    titles: Vec<String>,
) -> Res<()> {
    if state.syncing.load(Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "同期中はタグを書き換えられません",
            "Can’t edit tags while syncing"
        ));
    }
    if title.trim().is_empty()
        || artist.trim().is_empty()
        || titles.iter().any(|t| t.trim().is_empty())
    {
        return Err(mto_core::msg!(
            "アルバム名・アーティスト・曲名を入力してください",
            "Enter the album, artist and song titles"
        ));
    }
    let (lib, albums) = ensure_library(&state, false).await?;
    let roots = library_roots(&state);
    let covers = state.covers.clone();
    blocking(move || {
        let tracks = album_tracks(&lib, &albums, &key)?;
        if !tracks.iter().all(|t| props::editable(t.format)) {
            return Err(mto_core::msg!(
                "WAV と AIFF のタグは書き換えられません",
                "WAV and AIFF tags can’t be changed"
            ));
        }
        apply(
            &tracks,
            &pasted(&tracks, &title, &artist, &titles),
            &roots,
            covers.as_deref(),
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use mto_core::musicbrainz::CandidateTrack;

    #[test]
    fn plans_standard_layout() {
        let a = Path::new(r"E:\M\Unknown Artist\Audio CD X\01 Track 01.flac");
        let b = Path::new(r"E:\M\Unknown Artist\Audio CD X\02 Track 02.flac");
        let ct = |n: u32, title: &str| CandidateTrack {
            disc: 1,
            number: n,
            title: title.into(),
            artist: "歌手".into(),
            length_ms: None,
        };
        let c = AlbumCandidate {
            release_id: "r".into(),
            title: "夜明け: のうた".into(),
            artist: "歌手".into(),
            date: None,
            country: None,
            track_count: 2,
            tracks: vec![ct(1, "一"), ct(2, "二?")],
        };
        let d = plan_paths(Path::new(r"E:\M"), &[a, b], &c);
        assert_eq!(d[0], PathBuf::from(r"E:\M\歌手\夜明け： のうた\01 一.flac"));
        assert_eq!(
            d[1],
            PathBuf::from(r"E:\M\歌手\夜明け： のうた\02 二？.flac")
        );
    }

    #[test]
    fn picks_deepest_root() {
        let roots = [PathBuf::from(r"E:\M"), PathBuf::from(r"E:\M\Extra")];
        assert_eq!(
            root_of(&roots, Path::new(r"E:\M\Extra\a\b\c.flac")),
            PathBuf::from(r"E:\M\Extra")
        );
        assert_eq!(
            root_of(&roots, Path::new(r"E:\M\a\b\c.flac")),
            PathBuf::from(r"E:\M")
        );
    }
}
