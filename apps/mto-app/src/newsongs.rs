//! 増えた曲（ほかの方法でライブラリのフォルダーに入った曲）を MusicBrainz で調べて、
//! 曲名・アルバム名・ジャケットをアプリの中だけで付ける。ファイルは書き換えない。
//!
//! - 読み直したときに増えていた曲（`AppState::added`）をフォルダーごとにまとめる。
//! - タグとジャケットがそろっていれば何もしない。足りなければアルバム名（なければフォルダー名）で探し、
//!   曲数と全曲の長さ（差 3 秒以内）が合う候補が見つかればそのまま当てはめる。
//! - 当てはめられなかったものは「増えた曲の確認」で候補から選んでもらう。
//! - 曲名の分からないまま取り込んだ CD（アルバム名が「Audio CD …」）は、ファイルの長さから Disc ID を
//!   組み直して調べる。増えた曲でなくても、読み直したときに一度だけ調べる（取り込みのときに
//!   MusicBrainz につながらなかった盤を、あとから直すため）。

use crate::{AppState, LoadedLibrary, Res, base64, blocking, ensure_library, err, rel_key};
use mto_core::discid::Toc;
use mto_core::library::{self, Library};
use mto_core::musicbrainz::{self, AlbumCandidate, CandidateTrack, CdRelease, LookupError};
use mto_core::overrides::{Overrides, TagOverride};
use mto_core::rip::{self, RipMeta};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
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

/// Disc ID で調べた、曲名の分からない盤のフォルダー。アプリを開いているあいだは調べ直さない。
static DISCS_TRIED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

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
    /// 曲名の分からない盤で、まだ調べていないものがある（増えた曲がなくても調べる）。
    discs: bool,
    /// この調べで曲名を当てはめた（ライブラリを読み直す）。
    applied: bool,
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

/// 曲名の分からないまま取り込んだアルバムを、フォルダーごとに（曲の添え字の一覧）。
fn unknown_rips(lib: &Library) -> BTreeMap<String, Vec<usize>> {
    let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, t) in lib.tracks.iter().enumerate() {
        if t.tags
            .album
            .as_deref()
            .is_some_and(|a| RipMeta::unknown_disc_prefix(a).is_some())
        {
            out.entry(folder_key(t)).or_default().push(i);
        }
    }
    for v in out.values_mut() {
        v.sort_by(|&a, &b| order(&lib.tracks[a]).cmp(&order(&lib.tracks[b])));
    }
    out
}

/// 曲名の分からないまま取り込んだ盤なら、ファイルから組み直した目次。`tracks` は曲順に並べたもの。
fn rip_toc(tracks: &[&library::Track]) -> Option<Toc> {
    let album = tracks.first()?.tags.album.as_deref()?;
    let paths: Vec<&Path> = tracks.iter().map(|t| t.path.as_path()).collect();
    rip::toc_from_rip(album, &paths)
}

/// Disc ID で調べた盤を、候補の形にする。長さは盤の長さ（取り込んだファイルの長さ）。
fn disc_candidate(r: &CdRelease, tracks: &[&library::Track]) -> AlbumCandidate {
    AlbumCandidate {
        release_id: r.release_id.clone(),
        title: r.title.clone(),
        artist: r.artist.clone(),
        date: r.date.clone(),
        country: r.country.clone(),
        track_count: r.tracks.len() as u32,
        tracks: r
            .tracks
            .iter()
            .zip(tracks)
            .map(|(ct, t)| CandidateTrack {
                disc: r.disc_number,
                number: ct.number,
                title: ct.title.clone(),
                artist: ct.artist.clone(),
                length_ms: Some(t.duration_ms),
            })
            .collect(),
    }
}

/// 曲名の分からないまま取り込んだ盤なら、Disc ID で調べた候補（Disc ID がそのまま登録されている盤が先）。
/// MusicBrainz に完全一致する盤がなく `cddb_url` が指定されていれば、CDDB サーバーにも照合する。
/// そうでなければ None。
pub(crate) fn disc_candidates(
    tracks: &[&library::Track],
    cddb_url: Option<&str>,
) -> Option<Result<Vec<(bool, AlbumCandidate)>, LookupError>> {
    let toc = rip_toc(tracks)?;
    let (mut rs, mb_err) = match musicbrainz::lookup(&toc) {
        Ok(r) => (r, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    if !rs.iter().any(|r| r.exact)
        && let Some(url) = cddb_url
    {
        match mto_core::cddb::lookup(&toc, url) {
            Ok(extra) => rs.extend(extra),
            Err(e) if rs.is_empty() && mb_err.is_none() => return Some(Err(e)),
            Err(_) => {}
        }
    }
    if rs.is_empty()
        && let Some(e) = mb_err
    {
        return Some(Err(e));
    }
    rs.sort_by_key(|r| !r.exact);
    Some(Ok(rs
        .iter()
        .filter(|r| r.tracks.len() == tracks.len())
        .map(|r| (r.exact, disc_candidate(r, tracks)))
        .collect()))
}

/// 確認なしで当てはめてよい盤か。MusicBrainz の Disc ID が一致したものだけ。
/// CDDB の Disc ID は 8 桁で、別の CD と重なることがあるので、人に確かめてもらう。
fn trusted(exact: bool, c: &AlbumCandidate) -> bool {
    exact && !mto_core::cddb::is_cddb_id(&c.release_id)
}

/// 曲名の分からない盤を Disc ID で調べ、MusicBrainz にそのまま登録されている盤があれば当てはめる。
/// 曲名の分からない盤でなければ None。
fn apply_disc(
    tracks: &[&library::Track],
    cddb_url: Option<&str>,
    ov: &mut Overrides,
    covers: Option<&mto_core::covers::CoverCache>,
    has_cover: bool,
) -> Option<Status> {
    match disc_candidates(tracks, cddb_url)? {
        Ok(cands) => match cands.into_iter().find(|(exact, c)| trusted(*exact, c)) {
            Some((_, c)) => {
                set_overrides(ov, tracks, &c);
                if !has_cover {
                    set_cover(covers, tracks[0], &c.release_id);
                }
                Some(Status::Added)
            }
            None => Some(Status::Review),
        },
        Err(e) => {
            eprintln!("曲名の分からない CD を調べられません: {e}");
            Some(Status::Review)
        }
    }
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
pub(crate) fn order(t: &library::Track) -> (u32, u32, String) {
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
        discs: false,
        applied: false,
    }
}

/// 曲名の分からない盤で、アプリを開いてからまだ調べていないものがあるか。
fn untried_discs(lib: &Library) -> bool {
    let tried = DISCS_TRIED.lock().unwrap();
    unknown_rips(lib).keys().any(|f| !tried.contains(f))
}

fn added_list(state: &AppState) -> Vec<String> {
    state.added.lock().unwrap().clone()
}

/// 増えた曲の一覧（調べた結果つき）。増えていなければ空。
#[tauri::command]
pub async fn new_songs(state: State<'_, AppState>) -> Res<NewSongsView> {
    let (lib, _) = ensure_library(&state, false).await?;
    let mut v = view(&lib, &added_list(&state));
    v.discs = state.snapshot().scan.lookup_new && untried_discs(&lib);
    Ok(v)
}

/// まだ調べていないフォルダーを調べ、合うものは当てはめる。終わったら一覧を返す。
#[tauri::command]
pub async fn lookup_new_songs(state: State<'_, AppState>) -> Res<NewSongsView> {
    let (lib, albums) = ensure_library(&state, false).await?;
    let added = added_list(&state);
    let snap = state.snapshot();
    let lookup = snap.scan.lookup_new;
    let cddb_url = snap
        .cd
        .cddb_url
        .as_deref()
        .and_then(|u| mto_core::cddb::normalize_url(u).ok().flatten());
    let covers = state.covers.clone();
    let todo: Vec<(String, Vec<usize>)> = {
        let status = STATUS.lock().unwrap();
        groups(&lib, &added)
            .into_iter()
            .filter(|(f, _)| !status.contains_key(f))
            .collect()
    };
    // 増えた曲でない、曲名の分からない盤（増えた曲のほうは下でまとめて調べる）。
    let discs: Vec<(String, Vec<usize>)> = if lookup {
        let mut tried = DISCS_TRIED.lock().unwrap();
        unknown_rips(&lib)
            .into_iter()
            .filter(|(f, _)| !todo.iter().any(|(t, _)| t == f) && tried.insert(f.clone()))
            .collect()
    } else {
        Vec::new()
    };
    if todo.is_empty() && discs.is_empty() {
        return Ok(view(&lib, &added));
    }
    let l = lib.clone();
    let applied = blocking(move || {
        let mut ov = Overrides::load_from(&Overrides::default_path());
        let mut changed = false;
        for (_, idx) in discs {
            let tracks: Vec<&library::Track> = idx.iter().map(|&i| &l.tracks[i]).collect();
            // ジャケットは取り込みのときに付かなかったはずなので、見つかれば付ける。
            if apply_disc(
                &tracks,
                cddb_url.as_deref(),
                &mut ov,
                covers.as_deref(),
                false,
            ) == Some(Status::Added)
            {
                changed = true;
            }
        }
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
            } else if let Some(st) = {
                DISCS_TRIED.lock().unwrap().insert(folder.clone());
                apply_disc(
                    &tracks,
                    cddb_url.as_deref(),
                    &mut ov,
                    covers.as_deref(),
                    has_cover,
                )
            } {
                changed |= st == Status::Added;
                st
            } else {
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
    let mut v = view(&lib, &added);
    v.applied = applied;
    Ok(v)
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
    let release_id = (!c.release_id.is_empty() && !mto_core::cddb::is_cddb_id(&c.release_id))
        .then(|| c.release_id.clone());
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
                release_id: release_id.clone(),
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
    /// MusicBrainz に問い合わせられなかったとき。曲の一覧は出せるので、失敗にはしない。
    lookup_error: Option<String>,
}

/// 曲の一覧（候補と並べて見せる）。
pub(crate) fn review_files(tracks: &[&library::Track]) -> Vec<ReviewFile> {
    tracks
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
        .collect()
}

/// 確認する1枚の候補。`query` があればその語で探す（「検索…」）。
#[tauri::command]
pub async fn review_candidates(
    state: State<'_, AppState>,
    folder: String,
    query: Option<String>,
) -> Res<ReviewView> {
    let (lib, _) = ensure_library(&state, false).await?;
    let cddb_url = state
        .snapshot()
        .cd
        .cddb_url
        .as_deref()
        .and_then(|u| mto_core::cddb::normalize_url(u).ok().flatten());
    let added = added_list(&state);
    let idx = groups(&lib, &added).remove(&folder).ok_or(mto_core::msg!(
        "このフォルダーの曲が見つかりません",
        "No songs found in this folder"
    ))?;
    blocking(move || {
        let tracks: Vec<&library::Track> = idx.iter().map(|&i| &lib.tracks[i]).collect();
        let t0 = tracks[0];
        let query = query.filter(|q| !q.trim().is_empty());
        let mut lookup_error = None;
        // 曲名の分からない盤は、まず Disc ID で。見つからなければ名前で探してもらう。
        let by_disc = match query {
            None => match disc_candidates(&tracks, cddb_url.as_deref()).transpose() {
                Ok(v) => v.unwrap_or_default(),
                Err(e) => {
                    lookup_error = Some(e.to_string());
                    Vec::new()
                }
            },
            Some(_) => Vec::new(),
        };
        let (album, artist) = match query.as_deref().map(str::trim) {
            Some(q) => (q.to_string(), None),
            None if !by_disc.is_empty() || rip_toc(&tracks).is_some() => (String::new(), None),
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
        let candidates = if album.is_empty() {
            by_disc.into_iter().map(|(_, c)| c).take(3).collect()
        } else {
            match musicbrainz::search_albums(&album, artist.as_deref(), Some(tracks.len()), 3) {
                Ok(v) => v.into_iter().take(3).collect(),
                Err(e) => {
                    lookup_error = Some(e.to_string());
                    Vec::new()
                }
            }
        };
        Ok(ReviewView {
            files: review_files(&tracks),
            folder,
            candidates,
            lookup_error,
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
    let idx = groups(&lib, &added).remove(&folder).ok_or(mto_core::msg!(
        "このフォルダーの曲が見つかりません",
        "No songs found in this folder"
    ))?;
    let covers = state.covers.clone();
    let cddb_url = state
        .snapshot()
        .cd
        .cddb_url
        .as_deref()
        .and_then(|u| mto_core::cddb::normalize_url(u).ok().flatten());
    let l = lib.clone();
    let f = folder.clone();
    blocking(move || {
        let tracks: Vec<&library::Track> = idx.iter().map(|&i| &l.tracks[i]).collect();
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
    let covers = state.covers.clone().ok_or(mto_core::msg!(
        "ジャケットの置き場所がありません",
        "Nowhere to save the cover"
    ))?;
    blocking(move || {
        let dir = album_dir(&lib, &albums, &key)?;
        let img = std::fs::read(&path).map_err(err)?;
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
        .ok_or_else(|| mto_core::msg!("アルバムが見つかりません", "Album not found").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_exact_musicbrainz_disc_is_applied_without_asking() {
        let c = |id: &str| AlbumCandidate {
            release_id: id.into(),
            title: "A".into(),
            artist: "B".into(),
            date: None,
            country: None,
            track_count: 0,
            tracks: Vec::new(),
        };
        assert!(trusted(true, &c("0b1c5a9e-0000-4000-8000-000000000000")));
        assert!(!trusted(false, &c("0b1c5a9e-0000-4000-8000-000000000000")));
        assert!(!trusted(true, &c("cddb:misc/830abf0a")));
    }
}
