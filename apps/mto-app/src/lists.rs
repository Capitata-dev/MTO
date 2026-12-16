//! ライブラリの見方（アーティスト・曲・ジャンル・作曲者・フォルダーなど）と、プレイリスト。
//!
//! 中身は `mto_core::browse` と `mto_core::playlist`。ここは画面に渡す形にするだけ。

use crate::{AppState, Res, blocking, ensure_library, format_text, now_secs};
use mto_core::browse::{self, GroupBy, SongFilter, SongSort};
use mto_core::library::{self, Library};
use mto_core::playlist::{self, AutoRule, Playlist, PlaylistKind, Refresh};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
}

/// 曲を再生したことを残す（再生のスレッドから呼ぶ）。
pub fn record_play(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    let _ = state.update_playlists(|s| s.record_play(id, now_secs()));
}

/// アルバムの範囲の外でも機器に入れる曲（選んだプレイリストの曲と、1曲ずつ入れた曲）。
pub fn device_extra_tracks(
    state: &AppState,
    dev: &mto_core::settings::DeviceSettings,
) -> HashSet<String> {
    let mut out = device_playlist_tracks(state, &dev.playlists);
    out.extend(dev.songs.iter().cloned());
    out
}

/// 機器ごとに選んだプレイリストの曲（同期の範囲に足す）。
pub fn device_playlist_tracks(state: &AppState, playlists: &[String]) -> HashSet<String> {
    let store = state.playlists.lock().unwrap();
    playlists
        .iter()
        .filter_map(|id| store.get(id))
        .flat_map(|p| p.tracks().iter().cloned())
        .collect()
}

/// つながったばかりの機器に入れる自動プレイリストを選び直す（「機器を接続するたび」）。
/// ライブラリをまだ読み込んでいなければ None（読み込みを待たせないため。呼んだ側があとでもう一度呼ぶ）。
/// 返り値は選び直したかどうか。
pub fn refresh_on_connect(state: &AppState, playlists: &[String]) -> Option<bool> {
    let (lib, _) = state.cached_library()?;
    let mut changed = false;
    let _ = state.update_playlists(|s| {
        changed = !s
            .refresh_due(playlists, &lib, now_secs(), true, seed())
            .is_empty();
    });
    Some(changed)
}

// ---- ライブラリの見方 ----

/// 曲の一覧の 1 行。
#[derive(Serialize)]
pub struct SongRow {
    id: String,
    title: String,
    artist: String,
    album: String,
    album_key: String,
    no: Option<u32>,
    disc: Option<u32>,
    duration_ms: u64,
    year: Option<String>,
    genre: Option<String>,
    composer: Option<String>,
    /// ライブラリに入った時刻（UNIX 秒）。
    added: Option<u64>,
    format: String,
}

fn row(t: &library::Track) -> SongRow {
    SongRow {
        id: browse::track_id(t),
        title: browse::title_of(t),
        artist: browse::artist_of(t),
        album: t.tags.album.clone().unwrap_or_default(),
        album_key: library::album_key(t),
        no: t.tags.track,
        disc: t.tags.disc,
        duration_ms: t.duration_ms,
        year: browse::year_of(t),
        genre: t.extra.genre.clone(),
        composer: t.extra.composer.clone(),
        added: browse::added_of(t),
        format: format_text(t),
    }
}

/// アーティスト・アルバムアーティスト・ジャンル・作曲者・年でまとめた一覧。
#[tauri::command]
pub async fn library_groups(state: State<'_, AppState>, by: GroupBy) -> Res<Vec<browse::Group>> {
    let (lib, _) = ensure_library(&state, false).await?;
    blocking(move || Ok(browse::groups(&lib, by))).await
}

#[derive(Serialize)]
pub struct SongPage {
    /// 絞り込んだ曲の数（`offset` と `limit` で切る前）。
    total: usize,
    duration_ms: u64,
    songs: Vec<SongRow>,
}

/// 曲の一覧。`limit` を渡せば、`offset` から `limit` 曲だけ返す（長い一覧を少しずつ出すとき）。
#[tauri::command]
pub async fn library_songs(
    state: State<'_, AppState>,
    filter: Option<SongFilter>,
    sort: Option<SongSort>,
    desc: Option<bool>,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Res<SongPage> {
    let (lib, _) = ensure_library(&state, false).await?;
    blocking(move || {
        let idx = browse::songs(
            &lib,
            &filter.unwrap_or_default(),
            sort.unwrap_or_default(),
            desc.unwrap_or(false),
        );
        Ok(page(&lib, &idx, offset, limit))
    })
    .await
}

fn page(lib: &Library, idx: &[usize], offset: Option<usize>, limit: Option<usize>) -> SongPage {
    let start = offset.unwrap_or(0).min(idx.len());
    let end = limit.map_or(idx.len(), |l| (start + l).min(idx.len()));
    SongPage {
        total: idx.len(),
        duration_ms: idx.iter().map(|&i| lib.tracks[i].duration_ms).sum(),
        songs: idx[start..end]
            .iter()
            .map(|&i| row(&lib.tracks[i]))
            .collect(),
    }
}

/// 最近追加した曲（新しい順）。
#[tauri::command]
pub async fn library_recent(state: State<'_, AppState>, limit: Option<usize>) -> Res<SongPage> {
    let (lib, _) = ensure_library(&state, false).await?;
    blocking(move || {
        let idx = browse::recent(&lib, limit.unwrap_or(200));
        Ok(page(&lib, &idx, None, None))
    })
    .await
}

#[derive(Serialize)]
pub struct FolderPage {
    path: String,
    /// すぐ下のフォルダの名前と、その下の曲の数。
    folders: Vec<(String, usize)>,
    songs: Vec<SongRow>,
}

/// フォルダーの見方の 1 段分（`dir` はライブラリからの相対パス。いちばん上は空）。
#[tauri::command]
pub async fn library_folder(state: State<'_, AppState>, dir: Option<String>) -> Res<FolderPage> {
    let (lib, _) = ensure_library(&state, false).await?;
    blocking(move || {
        let f = browse::folder(&lib, dir.as_deref().unwrap_or(""));
        Ok(FolderPage {
            path: f.path,
            folders: f.folders,
            songs: f.tracks.iter().map(|&i| row(&lib.tracks[i])).collect(),
        })
    })
    .await
}

// ---- プレイリスト ----

/// プレイリストの一覧の 1 つ。
#[derive(Serialize)]
pub struct PlaylistSummary {
    id: String,
    name: String,
    /// 自動プレイリストなら、その選び方。自分で作るものは None。
    rule: Option<AutoRule>,
    size: Option<usize>,
    refresh: Option<Refresh>,
    exclude_previous: Option<bool>,
    /// ライブラリに見つかった曲の数と長さ（消えた曲は数えない）。
    tracks: usize,
    duration_ms: u64,
    /// 一覧のジャケット（最初の 4 枚のアルバムの鍵）。
    album_keys: Vec<String>,
    created: u64,
    updated: u64,
}

fn summarize(p: &Playlist, lib: &Library, pos: &HashMap<String, usize>) -> PlaylistSummary {
    let found: Vec<usize> = p
        .tracks()
        .iter()
        .filter_map(|id| pos.get(id).copied())
        .collect();
    let mut album_keys: Vec<String> = Vec::new();
    for &i in &found {
        let k = library::album_key(&lib.tracks[i]);
        if !album_keys.contains(&k) {
            album_keys.push(k);
            if album_keys.len() == 4 {
                break;
            }
        }
    }
    let (rule, size, refresh, exclude_previous) = match &p.kind {
        PlaylistKind::Auto {
            rule,
            size,
            refresh,
            exclude_previous,
            ..
        } => (
            Some(rule.clone()),
            Some(*size),
            Some(*refresh),
            Some(*exclude_previous),
        ),
        PlaylistKind::Manual { .. } => (None, None, None, None),
    };
    PlaylistSummary {
        id: p.id.clone(),
        name: p.name.clone(),
        rule,
        size,
        refresh,
        exclude_previous,
        tracks: found.len(),
        duration_ms: found.iter().map(|&i| lib.tracks[i].duration_ms).sum(),
        album_keys,
        created: p.created,
        updated: p.updated,
    }
}

fn positions(lib: &Library) -> HashMap<String, usize> {
    lib.tracks
        .iter()
        .enumerate()
        .map(|(i, t)| (browse::track_id(t), i))
        .collect()
}

async fn summary_of(state: &AppState, lib: &Arc<Library>, id: &str) -> Res<PlaylistSummary> {
    let store = state.playlists.lock().unwrap();
    let p = store.get(id).ok_or(mto_core::msg!(
        "プレイリストが見つかりません",
        "Playlist not found"
    ))?;
    Ok(summarize(p, lib, &positions(lib)))
}

/// プレイリストの一覧（自動プレイリストが先）。「毎日」の自動プレイリストは、日が変わっていれば選び直す。
#[tauri::command]
pub async fn playlists_list(state: State<'_, AppState>) -> Res<Vec<PlaylistSummary>> {
    let (lib, _) = ensure_library(&state, false).await?;
    let all: Vec<String> = state
        .playlists
        .lock()
        .unwrap()
        .lists
        .iter()
        .map(|p| p.id.clone())
        .collect();
    state.update_playlists(|s| {
        s.refresh_due(&all, &lib, now_secs(), false, seed());
    })?;
    let store = state.playlists.lock().unwrap().clone();
    blocking(move || {
        let pos = positions(&lib);
        let mut v: Vec<&Playlist> = store.lists.iter().collect();
        v.sort_by_key(|p| (!p.is_auto(), p.name.to_lowercase()));
        Ok(v.into_iter().map(|p| summarize(p, &lib, &pos)).collect())
    })
    .await
}

/// プレイリストの曲（並んだ順。ライブラリに見つからない曲は飛ばす）。
#[tauri::command]
pub async fn playlist_tracks(state: State<'_, AppState>, id: String) -> Res<Vec<SongRow>> {
    let (lib, _) = ensure_library(&state, false).await?;
    let ids = state
        .playlists
        .lock()
        .unwrap()
        .get(&id)
        .map(|p| p.tracks().to_vec())
        .ok_or(mto_core::msg!(
            "プレイリストが見つかりません",
            "Playlist not found"
        ))?;
    blocking(move || {
        let pos = positions(&lib);
        Ok(ids
            .iter()
            .filter_map(|i| pos.get(i))
            .map(|&i| row(&lib.tracks[i]))
            .collect())
    })
    .await
}

fn check_name(name: &str) -> Res<()> {
    if name.trim().is_empty() {
        return Err(mto_core::msg!("名前を入力してください", "Enter a name"));
    }
    Ok(())
}

/// 自分で作るプレイリストを作る（`ids` は最初に入れる曲。空でもよい）。
#[tauri::command]
pub async fn playlist_create(
    state: State<'_, AppState>,
    name: String,
    ids: Option<Vec<String>>,
) -> Res<PlaylistSummary> {
    check_name(&name)?;
    let (lib, _) = ensure_library(&state, false).await?;
    let mut id = String::new();
    state.update_playlists(|s| {
        id = s.create_manual(&name, ids.unwrap_or_default(), now_secs());
    })?;
    summary_of(&state, &lib, &id).await
}

/// 自分で作るプレイリストの曲を置き換える（足す・外す・並べ替えたあとの並びを渡す）。
#[tauri::command]
pub async fn playlist_set_tracks(
    state: State<'_, AppState>,
    id: String,
    ids: Vec<String>,
) -> Res<PlaylistSummary> {
    let (lib, _) = ensure_library(&state, false).await?;
    let mut ok = false;
    state.update_playlists(|s| ok = s.set_tracks(&id, ids, now_secs()))?;
    if !ok {
        return Err(mto_core::msg!(
            "自分で作ったプレイリストだけ曲を変えられます",
            "Only your own playlists can be edited"
        ));
    }
    summary_of(&state, &lib, &id).await
}

/// お気に入りの曲の id（新しく入れた順）。
#[tauri::command]
pub fn favorites(state: State<'_, AppState>) -> Vec<String> {
    state.playlists.lock().unwrap().favorites()
}

/// 曲をお気に入りに入れる・外す。`name` は初めて作るときのプレイリストの名前。
#[tauri::command]
pub fn set_favorite(
    state: State<'_, AppState>,
    id: String,
    on: bool,
    name: String,
) -> Res<Vec<String>> {
    state.update_playlists(|s| s.set_favorite(&id, on, &name, now_secs()))?;
    Ok(state.playlists.lock().unwrap().favorites())
}

/// アーティストのよく聴く曲（再生した回数の多い順。1回も聴いていない曲は入れない）。
#[tauri::command]
pub async fn most_played(
    state: State<'_, AppState>,
    artist: String,
    limit: usize,
) -> Res<Vec<SongRow>> {
    let (lib, _) = ensure_library(&state, false).await?;
    let counts = state.playlists.lock().unwrap().play_counts.clone();
    let key = artist.to_lowercase();
    let mut v: Vec<(u32, &library::Track)> = lib
        .tracks
        .iter()
        .filter(|t| {
            [t.tags.artist.as_deref(), t.tags.album_artist.as_deref()]
                .iter()
                .flatten()
                .any(|a| a.to_lowercase() == key)
        })
        .filter_map(|t| counts.get(&crate::rel_key(t)).map(|&c| (c, t)))
        .collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.0));
    Ok(v.into_iter().take(limit).map(|(_, t)| row(t)).collect())
}

/// 自分で作るプレイリストの最後に曲を足す（同じ曲がすでにあれば足さない）。
#[tauri::command]
pub async fn playlist_add(
    state: State<'_, AppState>,
    id: String,
    ids: Vec<String>,
) -> Res<PlaylistSummary> {
    let (lib, _) = ensure_library(&state, false).await?;
    let mut ok = false;
    state.update_playlists(|s| {
        if let Some(p) = s.get(&id).filter(|p| !p.is_auto()) {
            let mut t = p.tracks().to_vec();
            for i in ids {
                if !t.contains(&i) {
                    t.push(i);
                }
            }
            ok = s.set_tracks(&id, t, now_secs());
        }
    })?;
    if !ok {
        return Err(mto_core::msg!(
            "自分で作ったプレイリストだけ曲を足せます",
            "Songs can be added only to your own playlists"
        ));
    }
    summary_of(&state, &lib, &id).await
}

#[tauri::command]
pub async fn playlist_rename(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Res<PlaylistSummary> {
    check_name(&name)?;
    let (lib, _) = ensure_library(&state, false).await?;
    state.update_playlists(|s| {
        if let Some(p) = s.get_mut(&id) {
            p.name = name.trim().to_string();
        }
    })?;
    summary_of(&state, &lib, &id).await
}

/// プレイリストを消す。PC の曲は消さない。機器に置いたファイルは次の同期で片付ける。
#[tauri::command]
pub fn playlist_delete(state: State<'_, AppState>, id: String) -> Res<()> {
    state.update_playlists(|s| {
        s.delete(&id);
    })?;
    // 機器ごとの選択からも外す。
    state
        .update(|s| {
            for d in s.devices.values_mut() {
                d.playlists.retain(|p| *p != id);
            }
        })
        .map(|_| ())
}

/// 自動プレイリストを作る（すぐに曲を選ぶ）。
#[tauri::command]
pub async fn playlist_create_auto(
    state: State<'_, AppState>,
    name: String,
    rule: AutoRule,
    size: usize,
    refresh: Refresh,
    exclude_previous: bool,
) -> Res<PlaylistSummary> {
    check_name(&name)?;
    let (lib, _) = ensure_library(&state, false).await?;
    let mut id = String::new();
    state.update_playlists(|s| {
        id = s.create_auto(
            &name,
            rule,
            size,
            refresh,
            exclude_previous,
            &lib,
            now_secs(),
            seed(),
        );
    })?;
    summary_of(&state, &lib, &id).await
}

/// 自動プレイリストの設定を変える。選び方か曲数が変わったら選び直す。
#[tauri::command]
pub async fn playlist_update_auto(
    state: State<'_, AppState>,
    id: String,
    name: String,
    rule: AutoRule,
    size: usize,
    refresh: Refresh,
    exclude_previous: bool,
) -> Res<PlaylistSummary> {
    check_name(&name)?;
    let (lib, _) = ensure_library(&state, false).await?;
    state.update_playlists(|s| {
        let mut changed = false;
        if let Some(p) = s.get_mut(&id) {
            p.name = name.trim().to_string();
            if let PlaylistKind::Auto {
                rule: r,
                size: n,
                refresh: f,
                exclude_previous: e,
                ..
            } = &mut p.kind
            {
                changed = *r != rule || *n != size;
                *r = rule;
                *n = size;
                *f = refresh;
                *e = exclude_previous;
            }
        }
        if changed {
            s.refresh(&id, &lib, now_secs(), seed());
        }
    })?;
    summary_of(&state, &lib, &id).await
}

/// 自動プレイリストを今すぐ選び直す。
#[tauri::command]
pub async fn playlist_refresh(state: State<'_, AppState>, id: String) -> Res<PlaylistSummary> {
    let (lib, _) = ensure_library(&state, false).await?;
    state.update_playlists(|s| {
        s.refresh(&id, &lib, now_secs(), seed());
    })?;
    summary_of(&state, &lib, &id).await
}

#[derive(Serialize)]
pub struct PreviewView {
    tracks: usize,
    duration_ms: u64,
    songs: Vec<SongRow>,
}

/// 自動プレイリストを作る前に、今選ぶと入る曲を出す（「今接続すると入る曲」）。保存はしない。
#[tauri::command]
pub async fn playlist_preview(
    state: State<'_, AppState>,
    rule: AutoRule,
    size: usize,
) -> Res<PreviewView> {
    let (lib, _) = ensure_library(&state, false).await?;
    let store = state.playlists.lock().unwrap().clone();
    blocking(move || {
        let ids = playlist::preview(&store, &lib, &rule, size, now_secs(), seed());
        let pos = positions(&lib);
        let idx: Vec<usize> = ids.iter().filter_map(|i| pos.get(i).copied()).collect();
        Ok(PreviewView {
            tracks: idx.len(),
            duration_ms: idx.iter().map(|&i| lib.tracks[i].duration_ms).sum(),
            songs: idx.iter().map(|&i| row(&lib.tracks[i])).collect(),
        })
    })
    .await
}

/// 機器に入れるプレイリストを選ぶ（選んだプレイリストの曲も同期の範囲に入る）。
#[tauri::command]
pub fn set_device_playlists(
    state: State<'_, AppState>,
    id: String,
    playlists: Vec<String>,
) -> Res<mto_core::settings::Settings> {
    state.update(|s| {
        if let Some(d) = s.devices.get_mut(&id) {
            d.playlists = playlists;
        }
    })
}

/// 「同期で追加した曲」の自動プレイリストを作れる同期の一覧（機器 ID, 時刻, 曲数）。新しい順。
#[tauri::command]
pub fn sync_additions(state: State<'_, AppState>) -> Vec<(String, u64, usize)> {
    let store = state.playlists.lock().unwrap();
    let mut v: Vec<(String, u64, usize)> = store
        .sync_added
        .iter()
        .map(|s| (s.device.clone(), s.at, s.tracks.len()))
        .collect();
    v.sort_by_key(|s| std::cmp::Reverse(s.1));
    v
}
