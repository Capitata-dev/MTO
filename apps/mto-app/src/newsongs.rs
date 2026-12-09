//! 増えた曲（ほかの方法でライブラリのフォルダーに入った曲）を MusicBrainz で調べて、
//! 曲名・アルバム名・ジャケットをアプリの中だけで付ける。ファイルは書き換えない。
//!
//! - 読み直したときに増えていた曲（`AppState::added`）をフォルダーごとにまとめる。
//! - タグとジャケットがそろっていれば何もしない。足りなければアルバム名（なければフォルダー名）で探し、
//!   曲数と全曲の長さ（差 3 秒以内）が合う候補が見つかればそのまま当てはめる。
//! - 当てはめられなかったものは「増えた曲の確認」で候補から選んでもらう。

use crate::{AppState, LoadedLibrary, Res, base64, blocking, ensure_library, err, rel_key};
use mto_core::library::{self, Library};
use mto_core::musicbrainz::{self, AlbumCandidate};
use mto_core::overrides::{Overrides, TagOverride};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tauri::State;

/// 長さの差がこれ以内なら同じ曲とみる。
const LENGTH_TOLERANCE_MS: u64 = 3000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Status {
    /// 調べる前。
    Pending,
    /// タグとジャケットがもともとそろっていた。
    Ok,
    /// 調べて当てはめた（自動、または確認で適用）。
    Added,
    /// 要確認（候補が合わない・見つからない・調べない設定）。
    Review,
}

/// フォルダー（相対パス）ごとの結果。確認を閉じるまで残す。
static STATUS: LazyLock<Mutex<HashMap<String, Status>>> = LazyLock::new(Default::default);

#[derive(Serialize)]
pub struct NewAlbumView {
    /// ライブラリからの相対パス（`/` 区切り）。
    folder: String,
    /// フォルダーの場所（画面に出す）。
    path: String,
    title: String,
    artist: Option<String>,
    songs: usize,
    status: Status,
    /// ジャケットを引くアルバムの鍵。
    album_key: String,
}

#[derive(Serialize)]
pub struct NewSongsView {
    root: String,
    albums: Vec<NewAlbumView>,
    songs: usize,
}

/// 増えた曲をフォルダーごとに（曲の添え字の一覧）。
fn groups(lib: &Library, added: &[String]) -> BTreeMap<String, Vec<usize>> {
    let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, t) in lib.tracks.iter().enumerate() {
        if added.contains(&rel_key(t)) {
            out.entry(folder_key(t)).or_default().push(i);
        }
    }
    for v in out.values_mut() {
        v.sort_by(|&a, &b| order(&lib.tracks[a]).cmp(&order(&lib.tracks[b])));
    }
    out
}

fn folder_key(t: &library::Track) -> String {
    t.rel_path
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

fn folder_name(folder: &str) -> &str {
    folder.rsplit('/').next().unwrap_or(folder)
}

/// 曲の並び（ディスク、番号、ファイル名）。
fn order(t: &library::Track) -> (u32, u32, String) {
    (
        t.tags.disc.unwrap_or(1),
        t.tags.track.unwrap_or(u32::MAX),
        t.rel_path.to_string_lossy().to_lowercase(),
    )
}

fn view(lib: &Library, added: &[String]) -> NewSongsView {
    let status = STATUS.lock().unwrap();
    let g = groups(lib, added);
    let albums: Vec<NewAlbumView> = g
        .iter()
        .map(|(folder, idx)| {
            let t = &lib.tracks[idx[0]];
            NewAlbumView {
                folder: folder.clone(),
                path: t
                    .path
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                title: t
                    .tags
                    .album
                    .clone()
                    .unwrap_or_else(|| folder_name(folder).to_string()),
                artist: t
                    .tags
                    .album_artist
                    .clone()
                    .or_else(|| t.tags.artist.clone()),
                songs: idx.len(),
                status: status.get(folder).copied().unwrap_or(Status::Pending),
                album_key: library::album_key(t),
            }
        })
        .collect();
    NewSongsView {
        root: lib.root.to_string_lossy().into_owned(),
        songs: albums.iter().map(|a| a.songs).sum(),
        albums,
    }
}

fn added_list(state: &AppState) -> Vec<String> {
    state.added.lock().unwrap().clone()
}

/// 増えた曲の一覧（調べた結果つき）。増えていなければ空。
#[tauri::command]
pub async fn new_songs(state: State<'_, AppState>) -> Res<NewSongsView> {
    let (lib, _) = ensure_library(&state, false).await?;
    Ok(view(&lib, &added_list(&state)))
}

/// まだ調べていないフォルダーを調べ、合うものは当てはめる。終わったら一覧を返す。
#[tauri::command]
pub async fn lookup_new_songs(state: State<'_, AppState>) -> Res<NewSongsView> {
    let (lib, albums) = ensure_library(&state, false).await?;
    let added = added_list(&state);
    let lookup = state.snapshot().scan.lookup_new;
    let covers = state.covers.clone();
    let todo: Vec<(String, Vec<usize>)> = {
        let status = STATUS.lock().unwrap();
        groups(&lib, &added)
            .into_iter()
            .filter(|(f, _)| !status.contains_key(f))
            .collect()
    };
    if todo.is_empty() {
        return Ok(view(&lib, &added));
    }
    let l = lib.clone();
    let applied = blocking(move || {
        let mut ov = Overrides::load_from(&Overrides::default_path());
        let mut changed = false;
        let mut first = true;
        for (folder, idx) in todo {
            let tracks: Vec<&library::Track> = idx.iter().map(|&i| &l.tracks[i]).collect();
            let t0 = tracks[0];
            let has_cover = covers.as_ref().is_some_and(|c| {
                let key = library::album_key(t0);
                albums
                    .iter()
                    .find(|a| a.key == key)
                    .and_then(|a| c.get(&l, a))
                    .is_some()
            });
            let complete = has_cover
                && tracks
                    .iter()
                    .all(|t| t.tags.title.is_some() && t.tags.album.is_some());
            let st = if complete {
                Status::Ok
            } else if !lookup {
                Status::Review
            } else {
                if !first {
                    std::thread::sleep(Duration::from_millis(1100));
                }
                first = false;
                let album = t0
                    .tags
                    .album
                    .clone()
                    .unwrap_or_else(|| folder_name(&folder).to_string());
                let artist = t0
                    .tags
                    .album_artist
                    .clone()
                    .or_else(|| t0.tags.artist.clone());
                match musicbrainz::search_albums(&album, artist.as_deref(), Some(tracks.len()), 1) {
                    Ok(cands) => match cands.first() {
                        Some(c) if tracks.len() >= 3 && all_match(&tracks, c) => {
                            set_overrides(&mut ov, &tracks, c);
                            if !has_cover {
                                set_cover(covers.as_deref(), t0, &c.release_id);
                            }
                            changed = true;
                            Status::Added
                        }
                        _ => Status::Review,
                    },
                    Err(e) => {
                        eprintln!("増えた曲を調べられません: {e}");
                        Status::Review
                    }
                }
            };
            STATUS.lock().unwrap().insert(folder, st);
        }
        if changed {
            ov.save_to(&Overrides::default_path()).map_err(err)?;
        }
        Ok(changed)
    })
    .await?;
    let lib = if applied { reapply(&state).await? } else { lib };
    Ok(view(&lib, &added))
}

/// 全曲の長さが合うか（曲数も同じ）。
fn all_match(tracks: &[&library::Track], c: &AlbumCandidate) -> bool {
    c.tracks.len() == tracks.len()
        && tracks.iter().zip(&c.tracks).all(|(t, ct)| {
            ct.length_ms
                .is_some_and(|l| l.abs_diff(t.duration_ms) <= LENGTH_TOLERANCE_MS)
        })
}

fn set_overrides(ov: &mut Overrides, tracks: &[&library::Track], c: &AlbumCandidate) {
    for (t, ct) in tracks.iter().zip(&c.tracks) {
        ov.set(
            &t.path,
            TagOverride {
                album: Some(c.title.clone()),
                album_artist: Some(c.artist.clone()),
                artist: Some(ct.artist.clone()),
                title: Some(ct.title.clone()),
                track: Some(ct.number),
                disc: Some(ct.disc),
                date: c.date.clone(),
                genre: None,
                release_id: Some(c.release_id.clone()),
            },
        );
    }
}

fn set_cover(covers: Option<&mto_core::covers::CoverCache>, t: &library::Track, release: &str) {
    let (Some(c), Some(dir)) = (covers, t.path.parent()) else {
        return;
    };
    if let Some(img) = musicbrainz::front_cover(release)
        && let Err(e) = c.set_custom(dir, &img)
    {
        eprintln!("ジャケットを保存できません: {e}");
    }
}

/// 上書きの情報を、読み込み済みのライブラリに重ね直す。
async fn reapply(state: &AppState) -> Res<Arc<Library>> {
    let (lib, _) = ensure_library(state, false).await?;
    let (lib, albums) = blocking(move || {
        let mut l = (*lib).clone();
        Overrides::load_from(&Overrides::default_path()).apply(&mut l);
        let albums = l.albums();
        Ok((Arc::new(l), Arc::new(albums)))
    })
    .await?;
    let root = state.snapshot().library.unwrap_or_default();
    *state.library.lock().unwrap() = Some(LoadedLibrary {
        root,
        lib: lib.clone(),
        albums,
    });
    Ok(lib)
}

#[derive(Serialize)]
pub struct ReviewFile {
    id: String,
    /// ファイル名。
    file: String,
    duration_ms: u64,
}

#[derive(Serialize)]
pub struct ReviewView {
    folder: String,
    files: Vec<ReviewFile>,
    candidates: Vec<AlbumCandidate>,
}

/// 確認する1枚の候補。`query` があればその語で探す（「検索…」）。
#[tauri::command]
pub async fn review_candidates(
    state: State<'_, AppState>,
    folder: String,
    query: Option<String>,
) -> Res<ReviewView> {
    let (lib, _) = ensure_library(&state, false).await?;
    let added = added_list(&state);
    let idx = groups(&lib, &added)
        .remove(&folder)
        .ok_or("このフォルダーの曲が見つかりません")?;
    blocking(move || {
        let tracks: Vec<&library::Track> = idx.iter().map(|&i| &lib.tracks[i]).collect();
        let t0 = tracks[0];
        let (album, artist) = match query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            Some(q) => (q.to_string(), None),
            None => (
                t0.tags
                    .album
                    .clone()
                    .unwrap_or_else(|| folder_name(&folder).to_string()),
                t0.tags
                    .album_artist
                    .clone()
                    .or_else(|| t0.tags.artist.clone()),
            ),
        };
        let candidates =
            musicbrainz::search_albums(&album, artist.as_deref(), Some(tracks.len()), 3)
                .map_err(err)?
                .into_iter()
                .take(3)
                .collect();
        Ok(ReviewView {
            files: tracks
                .iter()
                .map(|t| ReviewFile {
                    id: rel_key(t),
                    file: t
                        .path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    duration_ms: t.duration_ms,
                })
                .collect(),
            folder,
            candidates,
        })
    })
    .await
}

/// 候補の小さなジャケット（`data:` の URL）。
#[tauri::command]
pub async fn candidate_cover(release_id: String) -> Res<Option<String>> {
    blocking(move || {
        Ok(musicbrainz::small_cover(&release_id)
            .map(|b| format!("data:image/jpeg;base64,{}", base64(&b))))
    })
    .await
}

/// 確認で選んだ候補を当てはめる。曲は並び順に組み合わせる。
#[tauri::command]
pub async fn apply_candidate(
    state: State<'_, AppState>,
    folder: String,
    release_id: String,
) -> Res<NewSongsView> {
    let (lib, _) = ensure_library(&state, false).await?;
    let added = added_list(&state);
    let idx = groups(&lib, &added)
        .remove(&folder)
        .ok_or("このフォルダーの曲が見つかりません")?;
    let covers = state.covers.clone();
    let l = lib.clone();
    let f = folder.clone();
    blocking(move || {
        let c = musicbrainz::release_candidate(&release_id).map_err(err)?;
        let tracks: Vec<&library::Track> = idx.iter().map(|&i| &l.tracks[i]).collect();
        let mut ov = Overrides::load_from(&Overrides::default_path());
        set_overrides(&mut ov, &tracks, &c);
        ov.save_to(&Overrides::default_path()).map_err(err)?;
        set_cover(covers.as_deref(), tracks[0], &release_id);
        STATUS.lock().unwrap().insert(f, Status::Added);
        Ok(())
    })
    .await?;
    let lib = reapply(&state).await?;
    Ok(view(&lib, &added))
}

/// 増えた曲のカードを閉じる（次に読み直して増えるまで出さない）。
#[tauri::command]
pub fn dismiss_new_songs(state: State<'_, AppState>) {
    state.added.lock().unwrap().clear();
    STATUS.lock().unwrap().clear();
}

/// ジャケットを選んだ画像に差し替える（アルバムの「画像を選択…」）。
#[tauri::command]
pub async fn set_album_image(state: State<'_, AppState>, key: String, path: String) -> Res<()> {
    let (lib, albums) = ensure_library(&state, false).await?;
    let covers = state
        .covers
        .clone()
        .ok_or("ジャケットの置き場所がありません")?;
    blocking(move || {
        let dir = album_dir(&lib, &albums, &key)?;
        let img = std::fs::read(&path).map_err(err)?;
        covers.set_custom(&dir, &img).map_err(err)
    })
    .await
}

/// アルバムの情報を MusicBrainz の候補で直す（アルバムの「MusicBrainz で探す…」）。
#[tauri::command]
pub async fn album_candidates(
    state: State<'_, AppState>,
    key: String,
    query: Option<String>,
) -> Res<Vec<AlbumCandidate>> {
    let (lib, albums) = ensure_library(&state, false).await?;
    let a = albums
        .iter()
        .find(|a| a.key == key)
        .ok_or("アルバムが見つかりません")?
        .clone();
    let _ = lib;
    blocking(move || {
        let q = query
            .filter(|q| !q.trim().is_empty())
            .unwrap_or_else(|| a.title.clone());
        let artist = (a.artist.trim() != "").then(|| a.artist.clone());
        musicbrainz::search_albums(&q, artist.as_deref(), Some(a.tracks), 3)
            .map(|v| v.into_iter().take(5).collect())
            .map_err(err)
    })
    .await
}

/// アルバムのジャケットを候補のものに差し替える。
#[tauri::command]
pub async fn set_album_cover_from(
    state: State<'_, AppState>,
    key: String,
    release_id: String,
) -> Res<()> {
    let (lib, albums) = ensure_library(&state, false).await?;
    let covers = state
        .covers
        .clone()
        .ok_or("ジャケットの置き場所がありません")?;
    blocking(move || {
        let dir = album_dir(&lib, &albums, &key)?;
        let img = musicbrainz::front_cover(&release_id).ok_or("ジャケットが見つかりません")?;
        covers.set_custom(&dir, &img).map_err(err)
    })
    .await
}

fn album_dir(lib: &Library, albums: &[library::AlbumInfo], key: &str) -> Res<PathBuf> {
    albums
        .iter()
        .find(|a| a.key == key)
        .and_then(|a| a.track_indexes.first())
        .and_then(|&i| lib.tracks[i].path.parent().map(Path::to_path_buf))
        .ok_or_else(|| "アルバムが見つかりません".to_string())
}
