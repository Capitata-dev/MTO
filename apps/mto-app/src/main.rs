//! Music Take-Out の画面（Tauri）。画面は `ui/`（React）、ここはその裏側。
//!
//! 機器の操作（COM / MTP）とライブラリの読み込みは、呼ばれるたびに別のスレッドで行う（`spawn_blocking`）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod background;
mod cd;
mod device_import;
mod drop_import;
mod ids;
mod link;
mod lists;
mod media;
mod newsongs;
mod player;
mod props;
mod relabel;
mod resample;
mod toast;
mod trash;

use mto_core::covers::{self, CoverCache};
use mto_core::format::{self, Decision};
use mto_core::layout::LayoutOptions;
use mto_core::library::{self, AlbumInfo, Library};
use mto_core::library_cache;
use mto_core::marker;
use mto_core::overrides::Overrides;
use mto_core::pc_manifest::PcManifest;
use mto_core::playlist::{self, Playlist, PlaylistStore};
use mto_core::register::{self, MusicDirCandidate};
use mto_core::settings::{
    CacheSettings, CdSettings, DeviceKind, DeviceSettings, LastSync, NotifySettings, PresetName,
    Scope, SeenInfo, Settings,
};
use mto_core::storage::{DeviceStorage, SyncWait, WaitReply, split_path};
use mto_core::sync::{self, Action, Manifest, Progress};
use mto_core::transcode::{Ffmpeg, TranscodeCache};
use mto_device::targets::{self, TargetInfo};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, State, WebviewWindow};

/// 最初に開くウィンドウの大きさ。画面の 86% くらい（広すぎる画面では 1480×940 まで）にして真ん中に置く。
fn fit_to_screen(window: &WebviewWindow) {
    let Ok(Some(monitor)) = window.current_monitor() else {
        return;
    };
    let scale = monitor.scale_factor();
    let area = monitor.work_area().size.to_logical::<f64>(scale);
    let width = (area.width * 0.86).clamp(900.0, 1480.0).min(area.width);
    let height = (area.height * 0.86).clamp(600.0, 940.0).min(area.height);
    let _ = window.set_size(LogicalSize::new(width, height));
    let _ = window.center();
}

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn mtime_secs(t: &library::Track) -> Option<u64> {
    t.modified
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

/// 読み込んだライブラリ（同じフォルダなら使い回す）。
struct LoadedLibrary {
    root: String,
    lib: Arc<Library>,
    albums: Arc<Vec<AlbumInfo>>,
}

struct AppState {
    /// 読み直したときに増えていた曲（`rel_key`）。「増えた曲の確認」で片付けるまで残す。
    added: Mutex<Vec<String>>,
    /// このアプリで書いた曲（曲名の分かった CD の取り込み）。増えた曲に数えない。
    own_files: Arc<Mutex<HashSet<PathBuf>>>,
    settings_path: PathBuf,
    settings: Mutex<Settings>,
    library: Mutex<Option<LoadedLibrary>>,
    covers: Option<Arc<CoverCache>>,
    /// 同期中は true。同時に2つ走らせない。
    syncing: AtomicBool,
    /// 中断の合図。
    cancel: Arc<AtomicBool>,
    /// 同期の前の待ちで、PC の側で押したボタン（0: なし、1: 今すぐ同期、2: 今回は同期しない）。
    aoa_decide: Arc<AtomicU8>,
    playlists_path: PathBuf,
    /// プレイリストと再生の記録（`playlists.json`）。
    playlists: Mutex<PlaylistStore>,
    /// 今つながっている登録済みの機器の ID（つながったばかりの機器を見分けるため）。
    connected: Mutex<HashSet<String>>,
    /// 曲とアルバムの MTO ID（`identity.json`）。
    ids: Arc<Mutex<ids::Ids>>,
}

impl AppState {
    fn snapshot(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    fn update(&self, f: impl FnOnce(&mut Settings)) -> Res<Settings> {
        let mut s = self.settings.lock().unwrap();
        f(&mut s);
        // ファイルには、アルバムを MTO ID で書く。
        self.ids
            .lock()
            .unwrap()
            .settings_to_disk(&s)
            .save_to(&self.settings_path)
            .map_err(err)?;
        Ok(s.clone())
    }

    fn update_playlists(&self, f: impl FnOnce(&mut PlaylistStore)) -> Res<()> {
        let mut s = self.playlists.lock().unwrap();
        f(&mut s);
        // ファイルには、曲を MTO ID で書く。
        self.ids
            .lock()
            .unwrap()
            .playlists_to_disk(&s)
            .save_to(&self.playlists_path)
            .map_err(err)
    }

    fn cached_library(&self) -> Option<(Arc<Library>, Arc<Vec<AlbumInfo>>)> {
        let root = self.snapshot().library?;
        let g = self.library.lock().unwrap();
        g.as_ref()
            .filter(|l| l.root == root)
            .map(|l| (l.lib.clone(), l.albums.clone()))
    }
}

/// 機器の操作を別のスレッドで行う。
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

/// ライブラリを読む（読み込み済みならそれを返す）。
async fn ensure_library(state: &AppState, force: bool) -> Res<(Arc<Library>, Arc<Vec<AlbumInfo>>)> {
    ensure_library_with(state, force, None).await
}

/// 読み込みの進み具合（ホームの「読み込み中」のカード）。
#[derive(Clone, Serialize)]
struct ScanProgress {
    done: usize,
    total: usize,
    albums: usize,
}

/// `ensure_library` と同じ。`app` があれば、読み込みの進み具合を `library-scan` で知らせる。
async fn ensure_library_with(
    state: &AppState,
    force: bool,
    app: Option<AppHandle>,
) -> Res<(Arc<Library>, Arc<Vec<AlbumInfo>>)> {
    if !force && let Some(l) = state.cached_library() {
        return Ok(l);
    }
    let settings = state.snapshot();
    let root = settings.library.clone().ok_or(mto_core::msg!(
        "ライブラリのフォルダーを選択してください",
        "Choose a library folder"
    ))?;
    let extras = settings.library_extra.clone();
    // 前に読んだもの（このプロセスで読んだもの、なければ控え）。
    let prev = state.cached_library().map(|(l, _)| l);
    let r = root.clone();
    let (lib, had_prev) = blocking(move || {
        let root_path = Path::new(&r);
        let cache_path = library_cache::default_path();
        // 控えはファイルのタグのまま（アプリの中だけの情報を重ねる前）。読み直しで使い回すのはこちら。
        let raw = library_cache::load(&cache_path, root_path).map(Arc::new);
        let prev = prev.or_else(|| raw.clone());
        let ov = Overrides::load_from(&Overrides::default_path());
        let roots: Vec<PathBuf> = std::iter::once(PathBuf::from(&r))
            .chain(extras.iter().map(PathBuf::from))
            .collect();
        // 起動したときは、控えがあればそれを使う（読み直しは画面から頼む）。外したフォルダーの曲は除く。
        if !force && let Some(p) = &prev {
            let mut l = (**p).clone();
            l.tracks
                .retain(|t| roots.iter().any(|x| t.path.starts_with(x)));
            ov.apply(&mut l);
            return Ok((l, true));
        }
        if !root_path.is_dir() {
            return Err(mto_core::msg!(
                "フォルダーが見つかりません: {r}",
                "Folder not found: {r}"
            ));
        }
        let reuse = raw.as_deref().or(prev.as_deref());
        let mut keys = std::collections::HashSet::new();
        let mut last = std::time::Instant::now();
        let base = std::cell::Cell::new(0usize);
        let mut progress = |done: usize, total: usize, t: &library::Track| {
            keys.insert(library::album_key(t));
            if let Some(app) = &app
                && (done == total || last.elapsed().as_millis() >= 150)
            {
                last = std::time::Instant::now();
                let p = ScanProgress {
                    done: base.get() + done,
                    total: base.get() + total,
                    albums: keys.len(),
                };
                let _ = app.emit("library-scan", p);
            }
        };
        let mut lib = library::scan_reuse(root_path, reuse, &mut progress);
        // 追加したフォルダー。曲の ID（相対パス）の頭にフォルダー名を付けて足す。
        for x in &extras {
            let x = Path::new(x);
            if !x.is_dir() {
                lib.errors.push((
                    x.to_path_buf(),
                    mto_core::msg!("フォルダーが見つかりません", "Folder not found").to_string(),
                ));
                continue;
            }
            base.set(lib.tracks.len());
            let other = library::scan_reuse(x, reuse, &mut progress);
            let prefix = library::folder_prefix(x, &lib.top_names());
            lib.add_folder(other, &prefix);
        }
        if let Err(e) = library_cache::save(&lib, &cache_path) {
            eprintln!("ライブラリの控えを書けません: {e}");
        }
        // アプリの中だけの情報は、控えを書いたあとで重ねる（控えはファイルのタグのまま）。
        ov.apply(&mut lib);
        Ok((lib, prev.is_some()))
    })
    .await?;
    // 曲とアルバムを MTO ID に結び付ける（docs/identity.md）。
    let ids = state.ids.clone();
    let own = state.own_files.clone();
    let (lib, albums, added, moved, renamed) = blocking(move || {
        let mut ids = ids.lock().unwrap();
        let first = ids.map.tracks.is_empty() || !had_prev;
        let r = ids.reconcile(&lib);
        // 新しく MTO ID を付けた曲が「増えた曲」。移っただけの曲は入らない。初めて読むときは数えない。
        let own = own.lock().unwrap();
        let added: Vec<String> = if first {
            Vec::new()
        } else {
            r.new_tracks
                .iter()
                .map(|&i| &lib.tracks[i])
                .filter(|t| !own.contains(&t.path))
                .map(rel_key)
                .collect()
        };
        let albums = lib.albums();
        Ok((Arc::new(lib), Arc::new(albums), added, r.moved, r.renamed))
    })
    .await?;
    follow_moves(state, &lib, &moved, &renamed)?;
    if !added.is_empty() {
        let mut a = state.added.lock().unwrap();
        for id in added {
            if !a.contains(&id) {
                a.push(id);
            }
        }
    }
    *state.library.lock().unwrap() = Some(LoadedLibrary {
        root,
        lib: lib.clone(),
        albums: albums.clone(),
    });
    Ok((lib, albums))
}

/// 場所が変わった曲と、名前が変わったアルバムに、記録を付け替える。
fn follow_moves(
    state: &AppState,
    lib: &Library,
    moved: &[(String, String)],
    renamed: &[(String, String)],
) -> Res<()> {
    if !moved.is_empty() {
        let m: HashMap<&str, &str> = moved
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        state.update_playlists(|p| p.map_tracks(|t| m.get(t).map(|s| s.to_string())))?;
        {
            let mut a = state.added.lock().unwrap();
            for x in a.iter_mut() {
                if let Some(n) = m.get(x.as_str()) {
                    *x = n.to_string();
                }
            }
        }
        // 差し替えたジャケットは、フォルダーごとに付け替える。
        if let Some(c) = &state.covers {
            let dirs: HashSet<(PathBuf, PathBuf)> = moved
                .iter()
                .filter_map(|(a, b)| {
                    let dir = |r: &str| {
                        let r = r.replace('/', std::path::MAIN_SEPARATOR_STR);
                        lib.root.join(r).parent().map(Path::to_path_buf)
                    };
                    Some((dir(a)?, dir(b)?)).filter(|(x, y)| x != y)
                })
                .collect();
            for (a, b) in dirs {
                if let Err(e) = c.move_custom(&a, &b) {
                    eprintln!("ジャケットを付け替えられません: {e}");
                }
            }
        }
    }
    if !renamed.is_empty() {
        let m: HashMap<&str, &str> = renamed
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        state.update(|s| s.map_albums(|a| m.get(a).map(|s| s.to_string())))?;
    }
    Ok(())
}

// ---- 設定 ----

/// エラーの文などを画面と同じ言語にする。画面が起動したときに呼ぶ。
#[tauri::command]
fn set_language(app: AppHandle, state: State<'_, AppState>, english: bool) {
    let changed = mto_core::lang::english() != english;
    mto_core::lang::set_english(english);
    // ウィンドウを出さずに起動したときも、同じ言語で通知を出すために覚えておく。
    if state.snapshot().english != Some(english) {
        let _ = state.update(|s| s.english = Some(english));
    }
    // 通知領域のメニューも、選んだ言語で作り直す。
    if changed && background::stays_in_tray(&state.snapshot().background) {
        background::stop_tray(&app);
        background::start_tray(&app);
    }
}

/// Windows の表示言語が日本語か（画面がまだ言語を知らせていないとき）。
fn system_is_japanese() -> bool {
    // LANGID の下 10 ビットが主言語。0x11 が日本語。
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3ff == 0x11
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.snapshot()
}

#[tauri::command]
fn set_library(state: State<'_, AppState>, path: String) -> Res<Settings> {
    *state.library.lock().unwrap() = None;
    state.update(|s| {
        s.library_extra.retain(|x| x != &path);
        s.library = Some(path)
    })
}

/// 追加したライブラリのフォルダーを決める（読み直しは画面から頼む）。
#[tauri::command]
fn set_library_extra(state: State<'_, AppState>, paths: Vec<String>) -> Res<Settings> {
    *state.library.lock().unwrap() = None;
    state.update(|s| {
        let main = s.library.clone();
        let mut out: Vec<String> = Vec::new();
        for p in paths {
            if Some(&p) != main.as_ref() && !out.contains(&p) {
                out.push(p);
            }
        }
        s.library_extra = out;
    })
}

#[tauri::command]
fn set_ffmpeg(state: State<'_, AppState>, path: Option<String>) -> Res<Settings> {
    state.update(|s| s.ffmpeg = path)
}

#[tauri::command]
fn set_cd_settings(state: State<'_, AppState>, mut cd: CdSettings) -> Res<Settings> {
    cd.cddb_url = match cd.cddb_url.as_deref() {
        Some(raw) => mto_core::cddb::normalize_url(raw)?,
        None => None,
    };
    state.update(|s| s.cd = cd)
}

#[tauri::command]
fn set_scan(state: State<'_, AppState>, scan: mto_core::settings::ScanSettings) -> Res<Settings> {
    state.update(|s| s.scan = scan)
}

/// 再生の設定（アップサンプリング・変換の品質・排他モード）。鳴っている曲にもすぐ効かせる。
#[tauri::command]
fn set_playback(
    state: State<'_, AppState>,
    player: State<'_, player::PlayerState>,
    playback: mto_core::settings::PlaybackSettings,
) -> Res<Settings> {
    let s = state.update(|s| s.playback = playback.clone())?;
    player::apply_playback(&player, &playback);
    Ok(s)
}

#[tauri::command]
fn set_notify(state: State<'_, AppState>, notify: NotifySettings) -> Res<Settings> {
    state.update(|s| s.notify = notify)
}

#[tauri::command]
fn set_cache(state: State<'_, AppState>, cache: CacheSettings) -> Res<Settings> {
    let max = cache.max_gb as u64 * 1_000_000_000;
    let on = cache.enabled;
    let s = state.update(|s| s.cache = cache)?;
    let dir = TranscodeCache::default_dir();
    if on {
        TranscodeCache::prune_dir(&dir, max);
    } else {
        TranscodeCache::clear_dir(&dir);
    }
    Ok(s)
}

/// 「このアプリについて」の文書をブラウザーで開く。開ける先は決まったものだけ。
#[tauri::command]
fn open_doc(which: String) -> Res<()> {
    const REPO: &str = "https://github.com/Capitata-dev/MTO";
    let url = match which.as_str() {
        "license" => format!("{REPO}/blob/main/LICENSE.md"),
        "third-party" => format!("{REPO}/blob/main/THIRD_PARTY_NOTICES.md"),
        "privacy" => format!("{REPO}/blob/main/PRIVACY.md"),
        "cddb" => {
            if mto_core::lang::english() {
                format!("{REPO}/blob/main/docs/cddb.md")
            } else {
                format!("{REPO}/blob/main/docs/cddb-ja.md")
            }
        }
        "github" => REPO.to_string(),
        "capitata" => "https://capitata.dev".to_string(),
        "ffmpeg" => "https://ffmpeg.org/download.html".to_string(),
        _ => {
            return Err(mto_core::msg!(
                "開けない文書です",
                "Can’t open this document"
            ));
        }
    };
    std::process::Command::new("explorer.exe")
        .arg(url)
        .spawn()
        .map_err(err)?;
    Ok(())
}

/// 保存してある変換結果の合計（バイト）。
#[tauri::command]
async fn cache_size() -> Res<u64> {
    blocking(|| Ok(TranscodeCache::size_of_dir(&TranscodeCache::default_dir()))).await
}

/// 保存してある変換結果を消す。
#[tauri::command]
async fn cache_clear() -> Res<u64> {
    blocking(|| Ok(TranscodeCache::clear_dir(&TranscodeCache::default_dir()))).await
}

// ---- ライブラリ ----

#[derive(Serialize)]
struct AlbumView {
    key: String,
    title: String,
    artist: String,
    year: Option<String>,
    tracks: usize,
    bytes: u64,
    /// ライブラリに入った日（曲のファイルの更新日時のうち、いちばん新しいもの。UNIX 秒）。
    added: Option<u64>,
    genre: Option<String>,
    duration_ms: u64,
}

#[derive(Serialize)]
struct LibraryView {
    root: String,
    songs: usize,
    albums: Vec<AlbumView>,
    unreadable: usize,
}

#[tauri::command]
async fn load_library(app: AppHandle, state: State<'_, AppState>, force: bool) -> Res<LibraryView> {
    let (lib, albums) = ensure_library_with(&state, force, Some(app)).await?;
    Ok(LibraryView {
        root: lib.root.to_string_lossy().into_owned(),
        songs: lib.tracks.len(),
        unreadable: lib.errors.len(),
        albums: albums
            .iter()
            .map(|a| {
                let ts = a.track_indexes.iter().map(|&i| &lib.tracks[i]);
                AlbumView {
                    key: a.key.clone(),
                    title: a.title.clone(),
                    artist: a.artist.clone(),
                    year: a.year.clone(),
                    tracks: a.tracks,
                    bytes: a.bytes,
                    added: ts.clone().filter_map(mtime_secs).max(),
                    genre: ts.clone().find_map(|t| t.extra.genre.clone()),
                    duration_ms: ts.map(|t| t.duration_ms).sum(),
                }
            })
            .collect(),
    })
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// アルバムのジャケット（`data:` の URL）。なければ None。
#[tauri::command]
async fn album_cover(state: State<'_, AppState>, key: String) -> Res<Option<String>> {
    let Some((lib, albums)) = state.cached_library() else {
        return Ok(None);
    };
    let Some(cache) = state.covers.clone() else {
        return Ok(None);
    };
    blocking(move || {
        let Some(album) = albums.iter().find(|a| a.key == key) else {
            return Ok(None);
        };
        Ok(cache
            .get(&lib, album)
            .map(|b| format!("data:image/jpeg;base64,{}", base64(&b))))
    })
    .await
}

#[derive(Serialize)]
struct TrackView {
    /// 機器ごとの状態を引く鍵（ライブラリからの相対パス）。
    id: String,
    no: Option<u32>,
    disc: Option<u32>,
    title: String,
    /// アルバムのアーティストと違うときだけ。
    artist: Option<String>,
    duration_ms: u64,
    format: String,
}

#[derive(Serialize)]
struct AlbumDetail {
    /// 形式の一覧（`FLAC · 96 kHz / 24 bit` など。再生中の画面と同じ順。混ざっていれば複数）。
    formats: Vec<String>,
    location: String,
    tracks: Vec<TrackView>,
}

fn format_text(t: &library::Track) -> String {
    let name = format!("{:?}", t.format).to_uppercase();
    match (t.bit_depth, t.sample_rate) {
        (Some(b), Some(r)) => format!("{name} · {} kHz / {b} bit", khz(r)),
        (None, Some(r)) => format!("{name} · {} kHz", khz(r)),
        _ => name,
    }
}

fn khz(r: u32) -> String {
    let k = r as f64 / 1000.0;
    if k.fract() == 0.0 {
        format!("{k:.0}")
    } else {
        format!("{k:.1}")
    }
}

fn rel_key(t: &library::Track) -> String {
    t.rel_path.to_string_lossy().replace('\\', "/")
}

/// アルバムの詳細（曲の一覧、形式、場所）。
#[tauri::command]
async fn album_detail(state: State<'_, AppState>, key: String) -> Res<AlbumDetail> {
    let (lib, albums) = ensure_library(&state, false).await?;
    let album = albums.iter().find(|a| a.key == key).ok_or(mto_core::msg!(
        "アルバムが見つかりません",
        "Album not found"
    ))?;
    let mut ts: Vec<&library::Track> = album
        .track_indexes
        .iter()
        .map(|&i| &lib.tracks[i])
        .collect();
    ts.sort_by_key(|t| {
        (
            t.tags.disc.unwrap_or(1),
            t.tags.track.unwrap_or(u32::MAX),
            t.stem(),
        )
    });
    let mut formats: Vec<String> = Vec::new();
    for t in &ts {
        let f = format_text(t);
        if !formats.contains(&f) {
            formats.push(f);
        }
    }
    let location = ts
        .first()
        .and_then(|t| t.path.parent())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(AlbumDetail {
        formats,
        location,
        tracks: ts
            .iter()
            .map(|t| {
                let artist = t.tags.artist.clone().filter(|a| *a != album.artist);
                TrackView {
                    id: rel_key(t),
                    no: t.tags.track,
                    disc: t.tags.disc,
                    title: t.tags.title.clone().unwrap_or_else(|| t.stem()),
                    artist,
                    duration_ms: t.duration_ms,
                    format: format_text(t),
                }
            })
            .collect(),
    })
}

#[derive(Serialize)]
struct TrackPlan {
    /// `in`（入っている）/ `add`（次回の同期で追加）/ `conflict`（同じ名前のファイルがあって入れない）
    state: &'static str,
    /// 変換して入れるなら、変換後の形（`24/48`、`MP3 320` など）。
    convert: Option<String>,
}

fn convert_short(d: &Decision) -> Option<String> {
    match d {
        Decision::Encode(e) => Some(
            match (e.codec, e.bit_depth, e.sample_rate, e.bitrate_kbps) {
                (format::Codec::Flac, Some(b), Some(r), _) => format!("{b}/{}", khz(r)),
                (c, _, _, Some(k)) => format!("{} {k}", format!("{c:?}").to_uppercase()),
                (c, _, _, _) => format!("{c:?}").to_uppercase(),
            },
        ),
        _ => None,
    }
}

/// つながっている機器で、アルバムの曲ごとの状態（同期の対象に入っている曲だけ）。
#[tauri::command]
async fn album_plan(
    state: State<'_, AppState>,
    key: String,
    target: String,
    id: String,
) -> Res<BTreeMap<String, TrackPlan>> {
    let dev = state
        .snapshot()
        .devices
        .get(&id)
        .cloned()
        .ok_or(mto_core::msg!(
            "この機器はまだ登録されていません",
            "This device isn’t set up yet"
        ))?;
    let (full, _) = ensure_library(&state, false).await?;
    check_route(&state.snapshot(), &target, &id)?;
    let extra = lists::device_extra_tracks(&state, &dev);
    blocking(move || {
        let p = prepare(&full, &dev, &id, &target, &extra)?;
        let mut out = BTreeMap::new();
        for i in &p.plan.items {
            let t = &p.lib.tracks[i.track];
            if library::album_key(t) != key {
                continue;
            }
            let state = match i.action {
                Action::Skip | Action::Adopt => "in",
                Action::Copy | Action::Update => "add",
                Action::Conflict => "conflict",
            };
            let convert = if state == "add" {
                convert_short(&i.decision)
            } else {
                None
            };
            out.insert(rel_key(t), TrackPlan { state, convert });
        }
        Ok(out)
    })
    .await
}

// ---- 機器 ----

#[derive(Serialize, Clone)]
struct DeviceView {
    /// 目印の ID。まだ登録していなければ None。
    id: Option<String>,
    /// つながっているときの様子。つながっていなければ None。
    info: Option<TargetInfo>,
    settings: Option<DeviceSettings>,
    connected: bool,
}

#[tauri::command]
async fn list_devices(app: AppHandle, state: State<'_, AppState>) -> Res<Vec<DeviceView>> {
    let settings = state.snapshot();
    let found = blocking(move || {
        let mut out = Vec::new();
        for info in targets::list_targets() {
            let read = link::open(&info.target).and_then(|s| marker::read_marker(s.as_ref()));
            let id = match read {
                Ok(m) => m.map(|m| m.id),
                // つないだ直後のドライブは、中を読めないことがある。登録していない機器と
                // 取り違えて登録の画面を出さないよう、読めるようになるまで一覧に出さない。
                Err(_) if info.transport == "drive" => continue,
                Err(_) => None,
            };
            out.push((info, id));
        }
        // MTO Link でつないでいるスマホ。
        out.extend(link::links().targets());
        Ok(out)
    })
    .await?;

    let mut views = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut updates: Vec<(String, TargetInfo)> = Vec::new();
    for (info, id) in found {
        let registered = id.as_ref().and_then(|i| settings.devices.get(i).cloned());
        if registered.is_none() && settings.ignored.contains(&info.stable_id) {
            continue;
        }
        if let (Some(i), Some(_)) = (&id, &registered) {
            seen_ids.insert(i.clone());
            updates.push((i.clone(), info.clone()));
        }
        views.push(DeviceView {
            id,
            settings: registered,
            info: Some(info),
            connected: true,
        });
    }
    for (id, s) in &settings.devices {
        if !seen_ids.contains(id) {
            views.push(DeviceView {
                id: Some(id.clone()),
                info: None,
                settings: Some(s.clone()),
                connected: false,
            });
        }
    }
    // つながったばかりの機器に入れる自動プレイリストを選び直す（「機器を接続するたび」）。
    let newly: Vec<String> = {
        let mut c = state.connected.lock().unwrap();
        let newly = seen_ids
            .iter()
            .filter(|i| !c.contains(*i))
            .cloned()
            .collect();
        *c = seen_ids.clone();
        newly
    };
    let mut refreshed = false;
    for id in newly {
        if let Some(d) = settings.devices.get(&id)
            && !d.playlists.is_empty()
        {
            match lists::refresh_on_connect(&state, &d.playlists) {
                Some(changed) => refreshed |= changed,
                // ライブラリの読み込みがまだなら、つながっていないことにして、次に見たときに選び直す。
                None => state.connected.lock().unwrap().retain(|c| *c != id),
            }
        }
    }
    // 選び直したら、画面にプレイリストを読み直させる（ジャケットと曲数が変わる）。
    if refreshed {
        let _ = app.emit("playlists-changed", ());
    }
    // つながっている登録済みの機器は、見えた様子を覚えておく（つないでいないときの表示用）。
    // 変わったときだけ書く（裏側が数秒ごとに読み直すので、毎回書くと設定のファイルを書き続ける）。
    updates.retain(|(id, info)| {
        settings
            .devices
            .get(id)
            .and_then(|d| d.last_seen.as_ref())
            .is_none_or(|p| {
                p.transport != info.transport
                    || p.storage_name != info.storage_name
                    || p.total_bytes != info.total_bytes
                    || p.free_bytes != info.free_bytes
            })
    });
    if !updates.is_empty() {
        let _ = state.update(|s| {
            for (id, info) in updates {
                if let Some(d) = s.devices.get_mut(&id) {
                    let prev = d.last_seen.take();
                    d.last_seen = Some(SeenInfo {
                        transport: info.transport.to_string(),
                        storage_name: info.storage_name.clone(),
                        total_bytes: info.total_bytes,
                        free_bytes: info.free_bytes,
                        mto_tracks: prev.as_ref().map(|p| p.mto_tracks).unwrap_or(0),
                        mto_bytes: prev.as_ref().map(|p| p.mto_bytes).unwrap_or(0),
                        at: now_secs(),
                        synced_albums: prev.map(|p| p.synced_albums).unwrap_or_default(),
                    });
                }
            }
        });
    }
    background::observe(&app, &views);
    Ok(views)
}

#[tauri::command]
async fn music_dirs(target: String) -> Res<Vec<MusicDirCandidate>> {
    blocking(move || {
        let s = link::open(&target).map_err(err)?;
        register::music_dir_candidates(s.as_ref()).map_err(err)
    })
    .await
}

/// 機器を登録する（目印を置き、設定を保存する）。すでに目印があれば、その ID の設定を書き換える。
#[tauri::command]
async fn register_device(
    state: State<'_, AppState>,
    target: String,
    settings: DeviceSettings,
) -> Res<String> {
    let t = target.clone();
    let id = blocking(move || {
        let s = link::open(&t).map_err(err)?;
        marker::ensure_marker(s.as_ref())
            .map(|(m, _)| m.id)
            .map_err(err)
    })
    .await?;
    link::links().set_marker(&target, &id);
    let keep = state.snapshot().devices.get(&id).cloned();
    // 登録を削除したあとにつなぎ直したときは、機器の中の記録（MTO が入れた曲）から、入れるアルバムと曲を引き継ぐ。
    // 空のまま始めると、次の同期で MTO が入れた曲がすべて削除の対象になる。
    let mut settings = settings;
    if keep.is_none()
        && settings.songs.is_empty()
        && let Scope::Albums { albums } = &settings.scope
        && albums.is_empty()
    {
        let (full, _) = ensure_library(&state, false).await?;
        let (t, dev_id) = (target.clone(), id.clone());
        let (albums, songs) = blocking(move || {
            let m = if t.starts_with("phonelink:") {
                PcManifest::load(&PcManifest::path_for(&dev_id))
                    .ok()
                    .flatten()
                    .map(|p| p.current)
                    .unwrap_or_default()
            } else {
                let s = link::open(&t).map_err(err)?;
                Manifest::load(s.as_ref()).map_err(err)?
            };
            Ok(restore_from_device(&full, &m))
        })
        .await?;
        settings.scope = Scope::Albums { albums };
        settings.songs = songs;
    }
    state.update(|s| {
        s.devices.insert(
            id.clone(),
            DeviceSettings {
                last_sync: settings
                    .last_sync
                    .clone()
                    .or(keep.as_ref().and_then(|k| k.last_sync.clone())),
                // プレイリストとアップサンプリングは別の命令で変える（今の登録画面は送ってこない）。
                playlists: keep
                    .as_ref()
                    .map(|k| k.playlists.clone())
                    .unwrap_or_default(),
                upsample: keep.as_ref().and_then(|k| k.upsample),
                last_seen: keep.and_then(|k| k.last_seen),
                ..settings
            },
        );
    })?;
    Ok(id)
}

/// 機器の記録にある曲から、入れるアルバムと1曲ずつの曲を組み立てる。
/// アルバムの曲の半分以上が入っていればアルバムごと、そうでなければ入っている曲だけを1曲ずつ入れる。
fn restore_from_device(full: &Library, m: &Manifest) -> (Vec<String>, Vec<String>) {
    let on: HashSet<&str> = m.files.values().map(|e| e.source.as_str()).collect();
    let mut by_album: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    for t in &full.tracks {
        let e = by_album.entry(library::album_key(t)).or_default();
        e.0 += 1;
        let k = rel_key(t);
        if on.contains(k.as_str()) {
            e.1.push(k);
        }
    }
    let (mut albums, mut songs) = (Vec::new(), Vec::new());
    for (key, (total, present)) in by_album {
        if present.is_empty() {
        } else if present.len() * 2 >= total {
            albums.push(key);
        } else {
            songs.extend(present);
        }
    }
    (albums, songs)
}

/// 登録済みの機器の設定を変える（つないでいなくてもよい）。
#[tauri::command]
fn update_device(
    state: State<'_, AppState>,
    id: String,
    settings: DeviceSettings,
) -> Res<Settings> {
    state.update(|s| {
        if let Some(d) = s.devices.get_mut(&id) {
            let keep_sync = d.last_sync.clone();
            let keep_seen = d.last_seen.clone();
            let keep_playlists = std::mem::take(&mut d.playlists);
            let keep_upsample = d.upsample;
            // 「すべてのアルバム」から「ドラッグして入れたアルバム」に戻すときは、機器に入っているアルバムを残す
            // （空のままだと、次の同期で機器の曲が全部消える）。画面の情報は古いことがあるので、ここで最新の記録を足す。
            let mut settings = settings;
            if matches!(d.scope, Scope::All)
                && let Scope::Albums { albums } = &mut settings.scope
                && let Some(seen) = &d.last_seen
            {
                for k in &seen.synced_albums {
                    if !albums.contains(k) {
                        albums.push(k.clone());
                    }
                }
            }
            *d = DeviceSettings {
                last_sync: keep_sync,
                last_seen: keep_seen,
                playlists: keep_playlists,
                upsample: keep_upsample,
                ..settings
            };
        }
    })
}

/// 機器の登録を解除する（設定から消すだけ。機器の中の曲と目印には触れない）。
/// 目印が残るので、もう一度登録すれば同じ機器として扱える。
#[tauri::command]
fn remove_device(state: State<'_, AppState>, id: String) -> Res<Settings> {
    if state.syncing.load(Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "同期中は登録を解除できません",
            "Can’t remove a device while syncing"
        ));
    }
    state.update(|s| {
        s.devices.remove(&id);
        s.links.retain(|_, v| *v != id);
    })
}

/// モバイル連携と AOA の送り先の一覧（スマホには触れない）。
#[derive(Serialize)]
struct RouteView {
    #[serde(flatten)]
    info: targets::RouteInfo,
    /// 結び付けてある機器の ID（モバイル連携だけ。AOA はつなぐまで分からない）。
    id: Option<String>,
}

#[tauri::command]
async fn list_routes(state: State<'_, AppState>) -> Res<Vec<RouteView>> {
    let settings = state.snapshot();
    let routes = blocking(|| Ok(targets::list_routes())).await?;
    Ok(routes
        .into_iter()
        .map(|info| RouteView {
            id: info
                .link_key
                .as_ref()
                .and_then(|k| settings.links.get(k))
                .filter(|id| settings.devices.contains_key(*id))
                .cloned(),
            info,
        })
        .collect())
}

/// Windows の通知を出す（アプリが前に出ていないとき、画面から呼ぶ）。
#[tauri::command]
fn os_notify(
    app: AppHandle,
    tag: String,
    title: String,
    body: String,
    buttons: Vec<toast::ToastButton>,
) -> Res<()> {
    toast::show(&app, &tag, &title, &body, &buttons).map_err(err)
}

#[tauri::command]
fn os_notify_hide(tag: String) {
    toast::hide(&tag);
}

/// 充電のためだけにつないだスマホ（上のバーの札）。「この機器を表示しない」にしたものは除く。
#[derive(Serialize)]
struct ChargingPhone {
    /// 「表示しない」に使う ID（`usb:<シリアル番号>`）。
    stable_id: String,
    name: String,
    serial: String,
    /// MTO Link とつなぐ様子。
    link: link::LinkState,
    /// つなげなかったときの理由。
    error: Option<String>,
}

#[tauri::command]
async fn charging_phones(state: State<'_, AppState>) -> Res<Vec<ChargingPhone>> {
    let ignored = state.snapshot().ignored;
    // テストのときは本物の USB 機器を見ない。
    if targets::test_root().is_some() {
        return Ok(Vec::new());
    }
    let phones = blocking(|| Ok(mto_device::aoa::list_charging_phones())).await?;
    let links = link::links();
    Ok(phones
        .into_iter()
        .filter_map(|p| {
            // MTO Link でつないでいるスマホは、機器の一覧に出る。
            let state = links.state_of(&p.serial)?;
            Some(ChargingPhone {
                stable_id: format!("usb:{}", p.serial),
                name: p.product,
                error: links.failure(&p.serial),
                link: state,
                serial: p.serial,
            })
        })
        .filter(|p| !ignored.contains(&p.stable_id))
        .collect())
}

/// MTO Link が入ったスマホとして覚える。`now` なら今すぐ AOA でつなぎ（USB の準備のあと）、
/// そうでなければケーブルを挿し直したときにつなぐ（「MTO Link を入れる…」）。
#[tauri::command]
async fn aoa_remember(state: State<'_, AppState>, serial: String, now: bool) -> Res<()> {
    state.update(|s| {
        if !s.aoa_phones.iter().any(|k| k.eq_ignore_ascii_case(&serial)) {
            s.aoa_phones.push(serial.clone());
        }
    })?;
    let links = link::links();
    if !now {
        links.wait_replug(&serial);
        return Ok(());
    }
    links.forget_failure(&serial);
    blocking(move || {
        links
            .open(&format!("aoa:{serial}"))
            .map(|_| ())
            .map_err(err)
    })
    .await
}

/// MTP でつないだ Android（新しい機器の登録の「MTO Link を入れる…」）を、MTO Link を入れるスマホとして覚える。
/// ケーブルを挿し直したらつなぐ。`retro`（「Android 5.0〜10」を選んだ）なら、MTP でつながっても切り替える
/// （つないで Android 6 以降と分かったら外す）。
#[tauri::command]
async fn aoa_remember_mtp(state: State<'_, AppState>, target: String, retro: bool) -> Res<()> {
    let pnp = target
        .strip_prefix("mtp:")
        .and_then(|t| t.split('|').next())
        .ok_or_else(|| {
            err(mto_core::msg!(
                "MTP の機器ではありません",
                "Not an MTP device"
            ))
        })?
        .to_owned();
    let serial = blocking(move || {
        mto_device::aoa::serial_of_mtp(&pnp).ok_or_else(|| {
            err(mto_core::msg!(
                "スマートフォンを見つけられませんでした",
                "Couldn’t find the phone"
            ))
        })
    })
    .await?;
    state.update(|s| {
        if !s.aoa_phones.iter().any(|k| k.eq_ignore_ascii_case(&serial)) {
            s.aoa_phones.push(serial.clone());
        }
        if retro
            && !s
                .aoa_mtp_phones
                .iter()
                .any(|k| k.eq_ignore_ascii_case(&serial))
        {
            s.aoa_mtp_phones.push(serial.clone());
        }
    })?;
    link::links().wait_replug(&serial);
    Ok(())
}

/// ペアにするダイアログの「キャンセル」。
#[tauri::command(async)]
fn aoa_pair_cancel(serial: String) {
    link::links().cancel_pair(&serial);
}

/// 同期の前の待ちで、PC の「今すぐ同期」（true）と「今回は同期しない」（false）。
#[tauri::command(async)]
fn aoa_decide(state: State<'_, AppState>, go: bool) {
    state
        .aoa_decide
        .store(if go { 1 } else { 2 }, Ordering::SeqCst);
}

/// USB の準備：winusb-swap のサービスを入れる（管理者の確認が出る）。インストーラーが済ませるので、
/// ふつうは要らない。アプリが Program Files にないと、サービスは入れるのを断る。
#[tauri::command]
async fn aoa_setup(app: AppHandle) -> Res<()> {
    let tool = app
        .path()
        .resource_dir()
        .map_err(err)?
        .join("winusb-swap")
        .join("winusb-swap.exe");
    if !tool.is_file() {
        return Err(mto_core::msg!(
            "winusb-swap.exe が見つかりません。Music Take-Out を再インストールしてください",
            "winusb-swap.exe not found. Reinstall Music Take-Out."
        ));
    }
    let me = std::env::current_exe().map_err(err)?;
    let q = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$p = Start-Process -FilePath '{}' -ArgumentList @('install','--app','{}','--allow','\"{}\"') -Verb RunAs -WindowStyle Hidden -Wait -PassThru; exit $p.ExitCode",
        q(&tool),
        mto_device::aoa::SWAP_APP,
        q(&me)
    );
    blocking(move || {
        use std::os::windows::process::CommandExt;
        let st = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(0x0800_0000)
            .status()
            .map_err(err)?;
        if mto_device::aoa::service_installed() {
            Ok(())
        } else {
            Err(mto_core::msg!(
                "USB の準備ができませんでした（{st}）",
                "USB setup failed ({st})"
            ))
        }
    })
    .await
}

/// モバイル連携のフォルダを、USB で登録した機器と結び付ける（`.mto` が見えないので、どの機器かはこれで決める）。
/// その機器を USB で一度同期して、PC に記録の控えがあることが要る。
#[tauri::command]
fn link_phone_link(state: State<'_, AppState>, target: String, id: String) -> Res<Settings> {
    let folder = target.strip_prefix("phonelink:").ok_or(mto_core::msg!(
        "モバイル連携の転送先を指定してください",
        "Choose a Phone Link target"
    ))?;
    if !state.snapshot().devices.contains_key(&id) {
        return Err(mto_core::msg!(
            "この機器はまだ登録されていません",
            "This device isn’t set up yet"
        ));
    }
    if PcManifest::load(&PcManifest::path_for(&id))
        .map_err(err)?
        .is_none()
    {
        return Err(mto_core::msg!(
            "この PC にこの機器の同期の記録がありません。先に USB で一度同期してください",
            "This PC has no sync record for this device. Sync once over USB first."
        ));
    }
    let key = mto_core::settings::phone_link_key(Path::new(folder));
    state.update(|s| {
        s.links.insert(key, id);
    })
}

/// MTP で登録した機器の目印と同期の記録を、AOA のスマホ側アプリに写す。
/// こうすると AOA でも同じ機器として扱い、MTP で入れた曲を MTO の曲として扱える。返り値は機器の ID。
#[tauri::command]
async fn link_aoa(state: State<'_, AppState>, mtp_target: String, serial: String) -> Res<String> {
    if state.syncing.load(Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "同期中は結び付けられません",
            "Can’t link while syncing"
        ));
    }
    if !mtp_target.starts_with("mtp:") {
        return Err(mto_core::msg!(
            "MTP の転送先を指定してください",
            "Choose an MTP target"
        ));
    }
    let id = blocking(move || {
        // MTP と AOA は同時に使えないので、先に MTP から読んで閉じる。
        let (m, manifest) = {
            let storage = link::open(&mtp_target).map_err(err)?;
            let m = marker::read_marker(storage.as_ref())
                .map_err(err)?
                .ok_or(mto_core::msg!(
                    "この機器はまだ登録されていません。先に MTP で一度同期してください",
                    "This device isn’t set up yet. Sync once over MTP first."
                ))?;
            (m, Manifest::load(storage.as_ref()).map_err(err)?)
        };
        let aoa = link::open(&format!("aoa:{serial}")).map_err(err)?;
        marker::write_marker(aoa.as_ref(), &m).map_err(err)?;
        manifest.save(aoa.as_ref()).map_err(err)?;
        Ok(m.id)
    })
    .await?;
    if !state.snapshot().devices.contains_key(&id) {
        return Err(mto_core::msg!(
            "目印は写しましたが、この PC ではこの機器が登録されていません",
            "Marker copied, but this device isn’t set up on this PC"
        ));
    }
    Ok(id)
}

/// AOA でつないだスマホの目印を読む（登録済みの機器なら、その ID）。スマホは AOA に切り替わる。
#[tauri::command]
async fn read_aoa_marker(serial: String) -> Res<Option<String>> {
    blocking(move || {
        let s = link::open(&format!("aoa:{serial}")).map_err(err)?;
        Ok(marker::read_marker(s.as_ref()).map_err(err)?.map(|m| m.id))
    })
    .await
}

/// 「今後聞かない」。
#[tauri::command]
fn ignore_device(
    state: State<'_, AppState>,
    stable_id: String,
    name: Option<String>,
) -> Res<Settings> {
    state.update(|s| {
        if let Some(n) = name.filter(|n| !n.is_empty()) {
            s.ignored_names.insert(stable_id.clone(), n);
        }
        if !s.ignored.contains(&stable_id) {
            s.ignored.push(stable_id);
        }
    })
}

/// アルバムを機器の範囲に入れる／外す。
#[tauri::command]
async fn set_album_included(
    state: State<'_, AppState>,
    id: String,
    key: String,
    include: bool,
) -> Res<Settings> {
    let (_, albums) = ensure_library(&state, false).await?;
    let keys: Vec<String> = albums.iter().map(|a| a.key.clone()).collect();
    state.update(|s| {
        if let Some(d) = s.devices.get_mut(&id) {
            d.scope.set(&key, include, &keys);
        }
    })
}

/// 1曲ずつ機器に入れる／外す（機器の欄の「楽曲」）。
#[tauri::command]
fn set_song_included(
    state: State<'_, AppState>,
    id: String,
    song: String,
    include: bool,
) -> Res<Settings> {
    state.update(|s| {
        if let Some(d) = s.devices.get_mut(&id) {
            d.songs.retain(|x| x != &song);
            if include {
                d.songs.push(song);
            }
        }
    })
}

/// アップサンプリングの上限のサンプルレートを決める（None で上げない）。
#[tauri::command]
fn set_device_upsample(state: State<'_, AppState>, id: String, rate: Option<u32>) -> Res<Settings> {
    if rate.is_some_and(|r| !(44_100..=768_000).contains(&r)) {
        return Err(mto_core::msg!(
            "サンプルレートは 44100 から 768000 の間で選択してください",
            "Choose a sample rate between 44100 and 768000"
        ));
    }
    state.update(|s| {
        if let Some(d) = s.devices.get_mut(&id) {
            d.upsample = rate;
        }
    })
}

#[tauri::command]
fn set_scope(state: State<'_, AppState>, id: String, scope: Scope) -> Res<Settings> {
    state.update(|s| {
        if let Some(d) = s.devices.get_mut(&id) {
            d.scope = scope;
        }
    })
}

// ---- 機器の様子と同期の計画 ----

#[derive(Serialize, Default)]
struct DeviceStatus {
    total_bytes: u64,
    free_bytes: u64,
    /// MTO が入れた曲（機器の記録から）。
    mto_bytes: u64,
    mto_tracks: usize,
    /// MTO が入れていないもの（容量 − 空き − MTO の曲）。
    other_bytes: u64,
    /// 次の同期で送る曲と、増える量（見積もり）。
    next_tracks: usize,
    next_bytes: u64,
    to_encode: usize,
    conflicts: Vec<String>,
    orphans: usize,
    /// 次の同期で消す曲（対象から外した曲）。`removing` は最大 200 曲。
    remove_tracks: usize,
    remove_bytes: u64,
    /// 次の同期で書き直す・消すプレイリストのファイル（曲を送るときは 0）。
    playlists_pending: usize,
    removing: Vec<RemovingView>,
    /// 次の同期で送るアルバム（同期の内容の「追加」）。
    adding: Vec<AddingView>,
    /// アルバムの鍵 → `in`（入っている）/ `add`（次の同期で入れる）/ `kept`（範囲外だが入っている）/ `out`
    album_states: BTreeMap<String, &'static str>,
    ffmpeg_missing: Option<String>,
    /// 同期すると、機器の「音楽の上限」を何バイト超えるか（超えなければ 0）。
    limit_over: u64,
}

#[derive(Serialize)]
struct RemovingView {
    title: String,
    artist: String,
    album_key: String,
}

#[derive(Serialize)]
struct AddingView {
    album_key: String,
    songs: usize,
    /// 変換するときの形式（短い名前）。
    convert: Option<String>,
}

struct Prepared {
    lib: Library,
    storage: Box<dyn DeviceStorage>,
    manifest: Manifest,
    plan: sync::Plan,
    /// PC 側の記録の控え（モバイル連携ではこれが正）。
    pc: PcManifest,
    pc_path: PathBuf,
    /// モバイル連携（機器の `.mto` を読み書きできない）。
    wireless: bool,
}

/// 同期の記録を書く。有線は機器と PC の控えの両方に、モバイル連携は PC の控えだけに書く。
fn save_manifest(
    storage: &dyn DeviceStorage,
    wireless: bool,
    pc: &mut PcManifest,
    pc_path: &Path,
    m: &Manifest,
) -> std::io::Result<()> {
    if wireless {
        pc.current = m.clone();
    } else {
        m.save(storage)?;
        *pc = PcManifest::wired(m);
    }
    pc.save(pc_path)
}

/// モバイル連携の送り先が、この機器と結び付けてあるか確かめる（`.mto` が見えないので、結び付けで決める）。
fn check_route(settings: &Settings, target: &str, id: &str) -> Res<()> {
    if let Some(folder) = target.strip_prefix("phonelink:") {
        let key = mto_core::settings::phone_link_key(Path::new(folder));
        if settings.links.get(&key).map(String::as_str) != Some(id) {
            return Err(mto_core::msg!(
                "このスマホのモバイル連携は、まだこの機器と関連付けていません。USB で接続して一度同期してから関連付けてください",
                "This phone’s Phone Link isn’t linked to this device yet. Sync once over USB, then link it."
            ));
        }
    }
    Ok(())
}

fn plan_for(
    lib: &Library,
    storage: &dyn DeviceStorage,
    manifest: &Manifest,
    dev: &DeviceSettings,
) -> Res<sync::Plan> {
    let cap = dev.kind.capability();
    let preset = dev.preset.preset();
    let info = dev.info_encoding;
    sync::plan(
        lib,
        storage,
        manifest,
        &split_path(&dev.music_dir),
        &LayoutOptions {
            folders: dev.layout,
            ..Default::default()
        },
        |t| format::decide_full(t, preset, &cap, info, dev.upsample),
    )
    .map_err(err)
}

/// 同期の計画を立てる。`extra` は範囲の外でも入れる曲（機器に入れるプレイリストの曲）。
///
/// 同期の記録は、有線なら機器の `.mto` から読み、モバイル連携で足した分（PC の控え）があれば当てる。
/// モバイル連携なら PC の控えだけを使う（docs/device-connections.md）。
fn prepare(
    full: &Library,
    dev: &DeviceSettings,
    id: &str,
    target: &str,
    extra: &HashSet<String>,
) -> Res<Prepared> {
    let lib =
        full.subset(|t| dev.scope.includes(&library::album_key(t)) || extra.contains(&rel_key(t)));
    let storage = link::open(target).map_err(err)?;
    let wireless = target.starts_with("phonelink:");
    let pc_path = PcManifest::path_for(id);
    let (manifest, pc) = if wireless {
        let p = PcManifest::load(&pc_path)
            .map_err(err)?
            .ok_or(mto_core::msg!(
                "この PC にこの機器の同期の記録がありません。先に USB で一度同期してください",
                "This PC has no sync record for this device. Sync once over USB first."
            ))?;
        (p.current.clone(), p)
    } else {
        let m = Manifest::load(storage.as_ref()).map_err(err)?;
        // 控えが壊れていたら作り直す（機器の記録が正）。
        let p = PcManifest::load(&pc_path).ok().flatten();
        let m = match &p {
            Some(p) if p.has_pending() => p.apply_to(&m),
            _ => m,
        };
        (m, p.unwrap_or_default())
    };
    let mut plan = plan_for(&lib, storage.as_ref(), &manifest, dev)?;
    // 対象から外した曲（元の曲はライブラリにある）は、同期のときに消す。
    let sources: HashSet<String> = full.tracks.iter().map(rel_key).collect();
    plan.mark_removals(|src| sources.contains(src));
    Ok(Prepared {
        lib,
        storage,
        manifest,
        plan,
        pc,
        pc_path,
        wireless,
    })
}

fn find_ffmpeg(settings: &Settings) -> Res<Ffmpeg> {
    Ffmpeg::find(settings.ffmpeg.as_deref().map(Path::new)).map_err(err)
}

#[tauri::command]
async fn device_status(
    state: State<'_, AppState>,
    target: String,
    id: String,
    total: u64,
    free: u64,
) -> Res<DeviceStatus> {
    let settings = state.snapshot();
    let dev = settings.devices.get(&id).cloned().ok_or(mto_core::msg!(
        "この機器はまだ登録されていません",
        "This device isn’t set up yet"
    ))?;
    let (full, albums) = ensure_library(&state, false).await?;
    check_route(&settings, &target, &id)?;
    let extra = lists::device_extra_tracks(&state, &dev);
    let max_bytes = dev.max_bytes;
    let (pl_lists, pl_old): (Vec<Playlist>, Vec<String>) = {
        let store = state.playlists.lock().unwrap();
        (
            dev.playlists
                .iter()
                .filter_map(|i| store.get(i).cloned())
                .collect(),
            store.written.get(&id).cloned().unwrap_or_default(),
        )
    };
    let dev_id = id.clone();
    let st = blocking(move || {
        let p = prepare(&full, &dev, &dev_id, &target, &extra)?;
        let mto_bytes: u64 = p.manifest.files.values().map(|e| e.size).sum();
        let mto_tracks = p.manifest.files.len();
        let used = total.saturating_sub(free);
        let next_tracks = p
            .plan
            .items
            .iter()
            .filter(|i| matches!(i.action, Action::Copy | Action::Update))
            .count();

        // アルバムごとの状態。
        let mut planned: HashMap<String, (usize, usize)> = HashMap::new(); // 鍵 → (曲数, 入っている曲数)
        for i in &p.plan.items {
            let e = planned
                .entry(library::album_key(&p.lib.tracks[i.track]))
                .or_default();
            e.0 += 1;
            if matches!(i.action, Action::Skip | Action::Adopt) {
                e.1 += 1;
            }
        }
        // 範囲外でも、MTO が入れて機器に残っているアルバム。
        let by_source: HashMap<String, String> = full
            .tracks
            .iter()
            .map(|t| {
                (
                    t.rel_path.to_string_lossy().replace('\\', "/"),
                    library::album_key(t),
                )
            })
            .collect();
        let on_device: HashSet<&String> = p
            .manifest
            .files
            .values()
            .filter_map(|e| by_source.get(&e.source))
            .collect();
        let mut album_states = BTreeMap::new();
        for a in albums.iter() {
            let s = match planned.get(&a.key) {
                Some((n, done)) if n == done => "in",
                Some(_) => "add",
                None if on_device.contains(&a.key) => "kept",
                None => "out",
            };
            album_states.insert(a.key.clone(), s);
        }

        // 送るアルバム（並びは計画の順）と、変換するときの形式。
        let mut adding: Vec<AddingView> = Vec::new();
        for i in p
            .plan
            .items
            .iter()
            .filter(|i| matches!(i.action, Action::Copy | Action::Update))
        {
            let key = library::album_key(&p.lib.tracks[i.track]);
            match adding.iter_mut().find(|a| a.album_key == key) {
                Some(a) => {
                    a.songs += 1;
                    if a.convert.is_none() {
                        a.convert = convert_short(&i.decision);
                    }
                }
                None => adding.push(AddingView {
                    album_key: key,
                    songs: 1,
                    convert: convert_short(&i.decision),
                }),
            }
        }

        let to_encode = p.plan.to_encode();
        // 曲を送らないときも、プレイリストを書き直すなら同期できるようにする。曲を送るときは、
        // 送ったあとの記録で中身が変わるので数えない（同期はどのみちできる）。
        let playlists_pending = if next_tracks == 0 {
            playlists_pending(
                p.storage.as_ref(),
                &split_path(&dev.music_dir),
                &p.manifest,
                &full,
                &pl_lists,
                &pl_old,
            )
        } else {
            0
        };
        let next_bytes = p.plan.bytes_to_send(&p.lib);
        let limit_over = max_bytes
            .map(|m| {
                (mto_bytes + next_bytes)
                    .saturating_sub(p.plan.bytes_to_remove())
                    .saturating_sub(m)
            })
            .unwrap_or(0);
        Ok(DeviceStatus {
            limit_over,
            playlists_pending,
            total_bytes: total,
            free_bytes: free,
            mto_bytes,
            mto_tracks,
            other_bytes: used.saturating_sub(mto_bytes),
            next_tracks,
            next_bytes,
            to_encode,
            conflicts: p
                .plan
                .items
                .iter()
                .filter(|i| i.action == Action::Conflict)
                .take(50)
                .map(|i| i.dest.join("/"))
                .collect(),
            orphans: p.plan.orphans.len(),
            remove_tracks: p.plan.remove.len(),
            remove_bytes: p.plan.bytes_to_remove(),
            removing: p
                .plan
                .remove
                .iter()
                .take(200)
                .map(|e| {
                    let t = full.tracks.iter().find(|t| rel_key(t) == e.source);
                    RemovingView {
                        title: t
                            .and_then(|t| t.tags.title.clone())
                            .unwrap_or_else(|| e.path.rsplit('/').next().unwrap_or("").to_string()),
                        artist: t
                            .and_then(|t| t.tags.artist.clone().or(t.tags.album_artist.clone()))
                            .unwrap_or_default(),
                        album_key: t.map(library::album_key).unwrap_or_default(),
                    }
                })
                .collect(),
            adding,
            album_states,
            ffmpeg_missing: if to_encode > 0 {
                find_ffmpeg(&settings).err()
            } else {
                None
            },
        })
    })
    .await?;
    let (mb, mt) = (st.mto_bytes, st.mto_tracks);
    let synced: Vec<String> = st
        .album_states
        .iter()
        .filter(|(_, s)| matches!(**s, "in" | "kept"))
        .map(|(k, _)| k.clone())
        .collect();
    let _ = state.update(|s| {
        if let Some(d) = s.devices.get_mut(&id)
            && let Some(seen) = d.last_seen.as_mut()
        {
            seen.mto_bytes = mb;
            seen.mto_tracks = mt;
            seen.synced_albums = synced;
        }
    });
    Ok(st)
}

/// 登録画面で、プリセットごとの送る量の見積もりを出す（ライブラリ全部を入れたとき）。
#[tauri::command]
async fn estimate_presets(
    state: State<'_, AppState>,
    kind: DeviceKind,
) -> Res<BTreeMap<String, u64>> {
    let (lib, _) = ensure_library(&state, false).await?;
    blocking(move || {
        let cap = kind.capability();
        let mut out = BTreeMap::new();
        for (name, p) in [
            ("original", PresetName::Original),
            ("flac", PresetName::Flac),
            ("mp3", PresetName::Mp3),
            ("opus", PresetName::Opus),
        ] {
            let preset = p.preset();
            let total: u64 = lib
                .tracks
                .iter()
                .map(|t| format::estimate_size(t, &format::decide(t, preset, &cap)))
                .sum();
            out.insert(name.to_string(), total);
        }
        Ok(out)
    })
    .await
}

// ---- 同期 ----

#[derive(Serialize, Clone)]
struct SyncAlbumRow {
    key: String,
    title: String,
    artist: String,
    tracks: usize,
    /// 変換するなら、その中身（`FLAC 24bit / 96kHz` など）。そのままなら None。
    convert: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum SyncEvent {
    /// MTO Link のスマホが同期の前に待っている（スマホの画面と同じ秒数を出す）。
    Waiting { wait: SyncWait },
    /// 同期を始めた。送るアルバムの一覧。
    Started {
        albums: Vec<SyncAlbumRow>,
        total_tracks: usize,
        total_bytes: u64,
    },
    /// 1曲を送り始めた。
    Track {
        index: usize,
        total: usize,
        album: String,
        title: String,
        bytes: u64,
    },
    /// 変換を始めた。
    Encoding { tag: String },
    /// 送っている曲の、書き進めた量（その曲の頭からのバイト数）。
    Bytes { done: u64 },
    /// 1曲を送り終えた（失敗も含む）。
    Finished {
        index: usize,
        total: usize,
        album: String,
        ok: bool,
        error: Option<String>,
    },
}

#[derive(Serialize, Clone)]
struct FailedView {
    album: String,
    title: String,
    /// `encode`（変換に失敗）/ `read`（元のファイルを読めない）/ `other`
    reason: &'static str,
    detail: String,
}

#[derive(Serialize, Clone)]
struct OutcomeView {
    copied: usize,
    adopted: usize,
    encoded: usize,
    replaced: usize,
    /// 対象から外して消した曲。
    removed: usize,
    bytes: u64,
    failed: Vec<FailedView>,
    cancelled: bool,
    /// スマホで「中止」が押された。
    cancelled_on_phone: bool,
    /// スマホか PC で「今回は同期しない」が選ばれた（何も送っていない）。
    skipped: bool,
    /// 途中で機器が外れた。
    disconnected: bool,
    /// 同期を終えたあとの機器の空き。読めなければ None。
    free_bytes: Option<u64>,
    /// 機器に置いたプレイリストの数。
    playlists: usize,
    /// 置けなかったプレイリスト（同じ名前の、MTO が置いていないファイルがあった、など）。
    playlist_problems: Vec<String>,
}

fn still_connected(target: &str) -> bool {
    if target.starts_with("aoa:") {
        return link::links().is_connected(target);
    }
    if target.starts_with("phonelink:") {
        return targets::list_routes().iter().any(|r| r.target == target);
    }
    // ドライブはそのドライブだけを時間切れなしで調べる。書き込み中は応えが遅く、
    // 一覧の時間切れにかかると、つながっているのに外れたと見なして同期を止めてしまう。
    if let Some(letter) = target.strip_prefix("drive:") {
        return mto_device::msc::volume(letter).is_some();
    }
    targets::list_targets().iter().any(|t| t.target == target)
}

fn convert_label(d: &Decision) -> Option<String> {
    match d {
        Decision::Encode(e) => Some(
            match (e.codec, e.bit_depth, e.sample_rate, e.bitrate_kbps) {
                (format::Codec::Flac, Some(b), Some(r), _) => {
                    format!("FLAC {b}bit / {}kHz", r as f64 / 1000.0)
                }
                (c, _, _, Some(k)) => format!("{c:?} {k}kbps").to_uppercase(),
                (c, _, _, _) => format!("{c:?}").to_uppercase(),
            },
        ),
        _ => None,
    }
}

#[derive(Serialize)]
struct FfmpegInfo {
    path: String,
    version: String,
    is_gpl: bool,
}

/// 使う FFmpeg（見つからなければエラーの文）。
#[tauri::command]
async fn ffmpeg_info(state: State<'_, AppState>) -> Res<FfmpegInfo> {
    let settings = state.snapshot();
    blocking(move || {
        let f = find_ffmpeg(&settings)?;
        Ok(FfmpegInfo {
            path: f.path.to_string_lossy().into_owned(),
            version: f.version,
            is_gpl: f.is_gpl,
        })
    })
    .await
}

/// 「登録しない機器」を元に戻す（つないだときにまた知らせる）。
#[tauri::command]
fn unignore_device(state: State<'_, AppState>, stable_id: String) -> Res<Settings> {
    state.update(|s| {
        s.ignored.retain(|i| *i != stable_id);
        s.ignored_names.remove(&stable_id);
    })
}

#[tauri::command]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// 主スレッドは同期中の知らせで混むので、そこを通さずにすぐ受け付ける。
#[tauri::command(async)]
fn cancel_sync(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
    background::mark_canceling();
}

#[tauri::command]
async fn start_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    target: String,
    id: String,
    skip_encode: Option<bool>,
    now: Option<bool>,
) -> Res<OutcomeView> {
    let skip_encode = skip_encode.unwrap_or(false);
    if state.syncing.swap(true, Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "ほかの同期を実行しています",
            "Another sync is running"
        ));
    }
    state.cancel.store(false, Ordering::SeqCst);
    let settings = state.snapshot();
    let tgt = target.clone();
    type Done = (
        sync::Outcome,
        Vec<FailedView>,
        Vec<String>,
        Vec<String>,
        Vec<String>,
        Option<u64>,
        // スマホで中止 / 今回は同期しない
        (bool, bool),
    );
    let result: Res<Done> = async {
        let dev = settings.devices.get(&id).cloned().ok_or(mto_core::msg!(
            "この機器はまだ登録されていません",
            "This device isn’t set up yet"
        ))?;
        check_route(&settings, &target, &id)?;
        let (full, _) = ensure_library(&state, false).await?;
        let cancel = state.cancel.clone();
        let decide = state.aoa_decide.clone();
        // `now`（PC で押した同期）は `hello` でスマホに伝え、スマホは数えずに始める。
        decide.store(0, Ordering::SeqCst);
        let dev_id = id.clone();
        let extra = lists::device_extra_tracks(&state, &dev);
        let (pl_lists, pl_old): (Vec<Playlist>, Vec<String>) = {
            let store = state.playlists.lock().unwrap();
            (
                dev.playlists
                    .iter()
                    .filter_map(|i| store.get(i).cloned())
                    .collect(),
                store.written.get(&id).cloned().unwrap_or_default(),
            )
        };
        blocking(move || {
            let mut p = prepare(&full, &dev, &dev_id, &target, &extra)?;
            // 「変換しない曲だけ同期」：変換が要る曲を今回は外す。
            if skip_encode {
                p.plan
                    .items
                    .retain(|i| !matches!(i.decision, Decision::Encode(_)));
            }
            let cache = if p.plan.to_encode() > 0 {
                Some(
                    TranscodeCache::new(TranscodeCache::default_dir(), find_ffmpeg(&settings)?)
                        .map_err(err)?,
                )
            } else {
                None
            };

            // MTO Link：スマホに「{n}秒後に同期」を出して待つ。PC の画面にも同じ秒数を出し、
            // PC の「今すぐ同期」「今回は同期しない」を伝える。「今回は同期しない」なら何も送らずに終える。
            let pc_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
            let go = p
                .storage
                .begin_sync(&pc_name, now.unwrap_or(false), &mut |w| {
                    background::sync_event(&app, SyncEvent::Waiting { wait: *w });
                    if cancel.load(Ordering::SeqCst) {
                        return WaitReply::GiveUp;
                    }
                    match decide.swap(0, Ordering::SeqCst) {
                        1 => WaitReply::Go,
                        2 => WaitReply::Skip,
                        _ if *w == SyncWait::Skipped => WaitReply::GiveUp,
                        _ => WaitReply::Keep,
                    }
                })
                .map_err(err)?;
            if !go {
                let cancelled = cancel.load(Ordering::SeqCst);
                let out = sync::Outcome {
                    cancelled,
                    ..Default::default()
                };
                return Ok((
                    out,
                    Vec::new(),
                    Vec::new(),
                    pl_old.clone(),
                    Vec::new(),
                    None,
                    (false, !cancelled),
                ));
            }

            // 送るアルバムの一覧（画面の表のため）。
            let mut rows: Vec<SyncAlbumRow> = Vec::new();
            for i in p
                .plan
                .items
                .iter()
                .filter(|i| matches!(i.action, Action::Copy | Action::Update | Action::Adopt))
            {
                let t = &p.lib.tracks[i.track];
                let key = library::album_key(t);
                match rows.iter_mut().find(|r| r.key == key) {
                    Some(r) => r.tracks += 1,
                    None => {
                        let (artist, title) = key.split_once('/').unwrap_or((&key, ""));
                        rows.push(SyncAlbumRow {
                            key: key.clone(),
                            title: title.to_string(),
                            artist: artist.to_string(),
                            tracks: 1,
                            convert: convert_label(&i.decision),
                        });
                    }
                }
            }
            let total_tracks = rows.iter().map(|r| r.tracks).sum();
            background::sync_event(
                &app,
                SyncEvent::Started {
                    albums: rows,
                    total_tracks,
                    total_bytes: p.plan.bytes_to_send(&p.lib),
                },
            );

            let tracks = p.lib.tracks.clone();
            // 新しく入れる曲（「同期で追加した曲」の自動プレイリストに使う）。
            let new_tracks: HashSet<usize> = p
                .plan
                .items
                .iter()
                .filter(|i| i.action == Action::Copy)
                .map(|i| i.track)
                .collect();
            let Prepared {
                lib,
                storage,
                mut manifest,
                mut plan,
                mut pc,
                pc_path,
                wireless,
            } = p;
            // スマホ（MTO Link）に進み具合を知らせ、スマホの「中止」を受け取る。
            let mut reporter = sync::Reporter::new(&lib, &plan);
            let phone_cancel = AtomicBool::new(false);
            let mut added: Vec<String> = Vec::new();
            let mut current_track = usize::MAX;
            let mut current_album = String::new();
            // 書き進めた量の知らせは、画面が追いつく程度（0.1 秒に 1 回）に間引く。
            let mut last_bytes = std::time::Instant::now();
            // 曲の転送に失敗したら、機器が外れていないかを見る。外れていたら残りの曲を
            // 1曲ずつ失敗させず（画面に曲名が次々に流れてしまう）、その場で止める。
            let lost = AtomicBool::new(false);
            let mut on_progress = |ev: Progress<'_>| {
                if let Some(r) = reporter.on(&ev)
                    && storage.report_sync(&r)
                {
                    phone_cancel.store(true, Ordering::SeqCst);
                }
                let e = match ev {
                    Progress::Start {
                        index,
                        total,
                        track,
                        bytes,
                        ..
                    } => {
                        let t = &tracks[track];
                        current_track = track;
                        current_album = library::album_key(t);
                        SyncEvent::Track {
                            index,
                            total,
                            album: current_album.clone(),
                            title: t.tags.title.clone().unwrap_or_else(|| t.stem()),
                            bytes,
                        }
                    }
                    Progress::Encoding { tag, .. } => SyncEvent::Encoding { tag },
                    Progress::Bytes { done, .. } => {
                        if last_bytes.elapsed() < std::time::Duration::from_millis(100) {
                            return;
                        }
                        last_bytes = std::time::Instant::now();
                        SyncEvent::Bytes { done }
                    }
                    Progress::Done { index, total } => {
                        if new_tracks.contains(&current_track) {
                            added.push(rel_key(&tracks[current_track]));
                        }
                        SyncEvent::Finished {
                            index,
                            total,
                            album: current_album.clone(),
                            ok: true,
                            error: None,
                        }
                    }
                    Progress::Failed {
                        index,
                        total,
                        error,
                    } => {
                        if !still_connected(&target) {
                            lost.store(true, Ordering::SeqCst);
                        }
                        SyncEvent::Finished {
                            index,
                            total,
                            album: current_album.clone(),
                            ok: false,
                            error: Some(error),
                        }
                    }
                };
                background::sync_event(&app, e);
            };
            let stop = || {
                cancel.load(Ordering::SeqCst)
                    || lost.load(Ordering::SeqCst)
                    || phone_cancel.load(Ordering::SeqCst)
            };
            let mut save =
                |m: &Manifest| save_manifest(storage.as_ref(), wireless, &mut pc, &pc_path, m);
            let mut out = sync::execute_with(
                &lib,
                storage.as_ref(),
                &mut manifest,
                &plan,
                cache.as_ref(),
                &stop,
                &mut save,
                &mut on_progress,
            )
            .map_err(err)?;
            // AOA: ほかの経路で入れた曲は、置き換えや削除にスマホでの確認が要る。まとめて 1 回確かめ、
            // 許可されたら（消えたので）もう一度計画して送る。
            if !out.failed.is_empty()
                && !out.cancelled
                && let Ok(Some((asked, true))) = storage.ask_pending_consent()
                && asked > 0
            {
                plan = plan_for(&lib, storage.as_ref(), &manifest, &dev)?;
                if skip_encode {
                    plan.items
                        .retain(|i| !matches!(i.decision, Decision::Encode(_)));
                }
                let again = sync::execute_with(
                    &lib,
                    storage.as_ref(),
                    &mut manifest,
                    &plan,
                    cache.as_ref(),
                    &stop,
                    &mut save,
                    &mut on_progress,
                )
                .map_err(err)?;
                out.copied += again.copied;
                out.adopted += again.adopted;
                out.encoded += again.encoded;
                out.replaced += again.replaced;
                out.bytes += again.bytes;
                out.failed = again.failed;
                out.cancelled = again.cancelled;
            }
            drop(on_progress);
            storage.report_sync(&reporter.finish(&out));
            let on_phone = phone_cancel.load(Ordering::SeqCst);
            // 失敗した曲を、アルバム・曲名と理由の種類にする。
            let failed = out
                .failed
                .iter()
                .map(|(dest, e)| {
                    let item = plan.items.iter().find(|i| &i.dest == dest);
                    let t = item.map(|i| &lib.tracks[i.track]);
                    let reason = match (item, t) {
                        (_, Some(t)) if !t.path.is_file() => "read",
                        (Some(i), _) if matches!(i.decision, Decision::Encode(_)) => "encode",
                        _ => "other",
                    };
                    FailedView {
                        album: t.and_then(|t| t.tags.album.clone()).unwrap_or_default(),
                        title: t
                            .map(|t| t.tags.title.clone().unwrap_or_else(|| t.stem()))
                            .unwrap_or_else(|| dest.join("/")),
                        reason,
                        detail: e.clone(),
                    }
                })
                .collect();
            // 選んだプレイリストを機器に置く（中断したときと、機器が外れたときは置かない）。
            let (written, problems) = if out.cancelled || !still_connected(&target) {
                (pl_old.clone(), Vec::new())
            } else {
                write_playlists(
                    storage.as_ref(),
                    &split_path(&dev.music_dir),
                    &manifest,
                    &full,
                    &pl_lists,
                    &pl_old,
                )
            };
            // 空きは、開いている送り先から読む（AOA を開き直すと、もう一度切り替えになるため）。
            let free = storage.free_bytes();
            Ok((
                out,
                failed,
                added,
                written,
                problems,
                free,
                (on_phone, false),
            ))
        })
        .await
    }
    .await;
    state.syncing.store(false, Ordering::SeqCst);
    // 変換したファイルの保存：オフなら消し、オンなら上限まで減らす。
    let cache = state.snapshot().cache;
    let _ = blocking(move || {
        let dir = TranscodeCache::default_dir();
        if cache.enabled {
            TranscodeCache::prune_dir(&dir, cache.max_gb as u64 * 1_000_000_000);
        } else {
            TranscodeCache::clear_dir(&dir);
        }
        Ok(())
    })
    .await;
    let (out, failed, added, pl_written, pl_problems, free_after, (on_phone, skipped)) =
        match result {
            Ok(r) => r,
            // 途中で機器が外れたら、エラーではなく「接続が切れました」として返す。
            Err(e) => {
                let t = tgt.clone();
                if blocking(move || Ok(still_connected(&t)))
                    .await
                    .unwrap_or(true)
                {
                    return Err(e);
                }
                return Ok(OutcomeView {
                    copied: 0,
                    adopted: 0,
                    encoded: 0,
                    replaced: 0,
                    removed: 0,
                    bytes: 0,
                    failed: Vec::new(),
                    cancelled: false,
                    cancelled_on_phone: false,
                    skipped: false,
                    disconnected: true,
                    free_bytes: None,
                    playlists: 0,
                    playlist_problems: Vec::new(),
                });
            }
        };
    if skipped {
        return Ok(OutcomeView {
            copied: 0,
            adopted: 0,
            encoded: 0,
            replaced: 0,
            removed: 0,
            bytes: 0,
            failed: Vec::new(),
            cancelled: false,
            cancelled_on_phone: false,
            skipped: true,
            disconnected: false,
            free_bytes: None,
            playlists: 0,
            playlist_problems: Vec::new(),
        });
    }
    let disconnected = if failed.is_empty() {
        false
    } else {
        let t = tgt.clone();
        !blocking(move || Ok(still_connected(&t)))
            .await
            .unwrap_or(true)
    };

    let free_bytes = if disconnected { None } else { free_after };

    let now = now_secs();
    let _ = state.update_playlists(|s| {
        s.record_sync(&id, now, added);
        s.written.insert(id.clone(), pl_written.clone());
    });
    let _ = state.update(|s| {
        if let Some(d) = s.devices.get_mut(&id) {
            d.last_sync = Some(LastSync {
                at: now,
                copied: out.copied,
                failed: out.failed.len(),
            });
        }
    });
    Ok(OutcomeView {
        copied: out.copied,
        adopted: out.adopted,
        encoded: out.encoded,
        replaced: out.replaced,
        removed: out.removed,
        bytes: out.bytes,
        failed,
        cancelled: out.cancelled,
        cancelled_on_phone: on_phone,
        skipped,
        disconnected,
        free_bytes,
        playlists: pl_written.len(),
        playlist_problems: pl_problems,
    })
}

/// 選んだプレイリストを置くときの中身：（ファイル名, m3u8 の中身）。中の曲は、機器に MTO が入れた曲
/// （記録にある曲）だけ。入っている曲がないものと、同じ名前が先にあるもの（説明を `problems` に足す）は外す。
fn playlist_files(
    music_dir: &[String],
    manifest: &Manifest,
    full: &Library,
    lists: &[Playlist],
    problems: &mut Vec<String>,
) -> Vec<(String, Vec<u8>)> {
    let on_device: HashMap<&str, &str> = manifest
        .files
        .values()
        .map(|e| (e.source.as_str(), e.path.as_str()))
        .collect();
    let by_id: HashMap<String, &library::Track> =
        full.tracks.iter().map(|t| (rel_key(t), t)).collect();
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    for p in lists {
        let entries: Vec<(Vec<String>, &library::Track)> = p
            .tracks()
            .iter()
            .filter_map(|id| {
                let t = by_id.get(id)?;
                let path = split_path(on_device.get(id.as_str())?);
                // 音楽フォルダからの相対パスにする。
                let under = path.len() > music_dir.len()
                    && path
                        .iter()
                        .zip(music_dir)
                        .all(|(a, b)| a.eq_ignore_ascii_case(b));
                under.then(|| (path[music_dir.len()..].to_vec(), *t))
            })
            .collect();
        if entries.is_empty() {
            continue;
        }
        let name = playlist::file_name(&p.name);
        if out.iter().any(|(w, _)| w.eq_ignore_ascii_case(&name)) {
            problems.push(mto_core::msg!(
                "{}: 同じ名前のプレイリストがほかにあります",
                "{}: another playlist has the same name",
                p.name
            ));
            continue;
        }
        out.push((name, playlist::m3u8(&entries)));
    }
    out
}

/// 次の同期で書き直す・消すプレイリストのファイルの数（曲を送らなくても同期できるように）。
/// 機器のファイルを読んで、中身が同じなら数えない。MTO が置いていない同じ名前のファイルは数えない。
fn playlists_pending(
    storage: &dyn DeviceStorage,
    music_dir: &[String],
    manifest: &Manifest,
    full: &Library,
    lists: &[Playlist],
    old: &[String],
) -> usize {
    let want = playlist_files(music_dir, manifest, full, lists, &mut Vec::new());
    let path = |name: &str| {
        let mut p = music_dir.to_vec();
        p.push(name.to_owned());
        p
    };
    let ours = |name: &str| old.iter().any(|o| o.eq_ignore_ascii_case(name));
    let changed = want
        .iter()
        .filter(|(name, data)| match storage.read_file(&path(name)) {
            Ok(have) => ours(name) && have != *data,
            Err(_) => true,
        })
        .count();
    let gone = old
        .iter()
        .filter(|o| !want.iter().any(|(w, _)| w.eq_ignore_ascii_case(o)))
        .count();
    changed + gone
}

/// 選んだプレイリストを、機器の音楽フォルダのいちばん上に `<名前>.m3u8` として置く。
/// 中の曲は、機器に MTO が入れた曲（記録にある曲）だけ。前に置いて今は選んでいないものは消す。
/// MTO が置いていない同じ名前のファイルがあれば、上書きせずに飛ばす。
/// 返り値は（今置いているファイル名, 置けなかったものの説明）。
fn write_playlists(
    storage: &dyn DeviceStorage,
    music_dir: &[String],
    manifest: &Manifest,
    full: &Library,
    lists: &[Playlist],
    old: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut problems = Vec::new();
    let want = playlist_files(music_dir, manifest, full, lists, &mut problems);
    let mut written: Vec<String> = Vec::new();
    for (name, data) in want {
        let mut path = music_dir.to_vec();
        path.push(name.clone());
        let ours = old.iter().any(|o| o.eq_ignore_ascii_case(&name));
        if !ours && storage.exists(&path).unwrap_or(false) {
            problems.push(mto_core::msg!(
                "{name}: 同じ名前のファイルが機器にあります",
                "{name}: a file with the same name is on the device"
            ));
            continue;
        }
        match storage.write_bytes(&path, &data) {
            Ok(()) => written.push(name),
            Err(e) => {
                problems.push(format!("{name}: {e}"));
                // 前に置いたものは残っているので、記録からも外さない。
                if ours {
                    written.push(name);
                }
            }
        }
    }
    for o in old {
        if written.iter().any(|w| w.eq_ignore_ascii_case(o)) {
            continue;
        }
        let mut path = music_dir.to_vec();
        path.push(o.clone());
        match storage.remove(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // 消せなければ、次の同期でまた消す。
            Err(_) => written.push(o.clone()),
        }
    }
    (written, problems)
}

fn main() {
    let settings_path = Settings::default_path();
    let ids = ids::Ids::load();
    let mut settings = Settings::load_from(&settings_path).unwrap_or_default();
    ids.settings_from_disk(&mut settings);
    // 通知などの言語。画面が決めたものがあればそれ、なければ Windows の表示言語。
    mto_core::lang::set_english(settings.english.unwrap_or_else(|| !system_is_japanese()));
    let playlists_path = PlaylistStore::default_path();
    let mut playlists = PlaylistStore::load_from(&playlists_path).unwrap_or_default();
    ids.playlists_from_disk(&mut playlists);
    let covers = CoverCache::new(covers::default_dir(), 360)
        .ok()
        .map(Arc::new);
    let mut builder = tauri::Builder::default();
    // テスト（`MTO_TEST_DEVICES` があるとき。tools/e2e が起動する）は、ふだんのアプリと並べて動かす。
    // 設定などは、起動する側が LOCALAPPDATA をテスト用のフォルダーに向けて分ける。
    if targets::test_root().is_none() {
        // 2つ目を開こうとしたら、開いている窓を前に出す（同じ設定ファイルを2つで書き合わないように）。
        // `--quit` は終了の頼み（インストーラーが、更新やアンインストールの前に送る）。
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--quit") {
                background::quit(app);
            } else {
                background::show_window(app);
            }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // 終了を頼まれたが、ほかに動いているものがなかった。
            if std::env::args().any(|a| a == "--quit") {
                std::process::exit(0);
            }
            toast::register();
            let handle = app.handle().clone();
            let bg = app.state::<AppState>().snapshot().background;
            // Windows の起動のとき（`--background`）は、ウィンドウを出さずに通知領域だけで始める。
            if !(background::started_in_background() && background::stays_in_tray(&bg)) {
                background::create_window(&handle);
            }
            if background::stays_in_tray(&bg) {
                background::start_tray(&handle);
            }
            background::apply_autostart(bg.start_at_login);
            link::start(handle.clone());
            background::start(handle);
            media::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                background::on_close_requested(window.app_handle(), window, api);
            }
        })
        .manage(AppState {
            added: Mutex::new(Vec::new()),
            own_files: Default::default(),
            settings_path,
            settings: Mutex::new(settings),
            library: Mutex::new(None),
            covers,
            syncing: AtomicBool::new(false),
            cancel: Arc::new(AtomicBool::new(false)),
            aoa_decide: Arc::new(AtomicU8::new(0)),
            playlists_path,
            playlists: Mutex::new(playlists),
            connected: Mutex::new(HashSet::new()),
            ids: Arc::new(Mutex::new(ids)),
        })
        .manage(cd::CdState::default())
        .manage(player::PlayerState::default())
        .invoke_handler(tauri::generate_handler![
            set_language,
            background::bg_state,
            background::bg_sync,
            background::bg_close_sync,
            background::bg_unqueue,
            background::bg_ui_busy,
            background::set_background,
            cd::cd_search,
            set_song_included,
            set_library_extra,
            set_playback,
            newsongs::new_songs,
            newsongs::lookup_new_songs,
            newsongs::review_candidates,
            newsongs::candidate_cover,
            newsongs::apply_candidate,
            newsongs::dismiss_new_songs,
            newsongs::set_album_image,
            relabel::album_match,
            relabel::album_apply,
            relabel::album_paste_plan,
            relabel::album_paste_apply,
            get_settings,
            set_library,
            set_ffmpeg,
            set_cd_settings,
            set_notify,
            set_scan,
            set_cache,
            cache_size,
            cache_clear,
            open_doc,
            load_library,
            album_cover,
            album_detail,
            album_plan,
            ffmpeg_info,
            unignore_device,
            app_version,
            list_devices,
            music_dirs,
            register_device,
            update_device,
            ignore_device,
            remove_device,
            device_import::device_only_albums,
            device_import::import_from_device,
            trash::delete_songs,
            drop_import::import_dropped,
            background::eject_device,
            set_album_included,
            set_scope,
            set_device_upsample,
            device_status,
            estimate_presets,
            cancel_sync,
            start_sync,
            cd::cd_drives,
            cd::cd_info,
            cd::cd_cover,
            cd::cd_cancel,
            cd::cd_tray,
            props::props_read,
            props::props_save,
            props::reveal,
            cd::cd_toggle_tray,
            cd::cd_rip,
            player::player_play,
            player::player_play_next,
            player::player_toggle,
            player::player_next,
            player::player_prev,
            player::player_seek,
            player::player_set_shuffle,
            player::player_set_repeat,
            player::player_state,
            player::player_restore,
            player::player_set_volume,
            player::player_stop,
            player::player_queue,
            player::player_queue_remove,
            player::player_queue_move,
            player::player_queue_jump,
            player::player_autoplay_jump,
            lists::library_groups,
            lists::library_songs,
            lists::library_recent,
            lists::library_folder,
            lists::playlists_list,
            lists::playlist_tracks,
            lists::playlist_create,
            lists::playlist_set_tracks,
            lists::playlist_add,
            lists::favorites,
            lists::set_favorite,
            lists::most_played,
            lists::playlist_rename,
            lists::playlist_delete,
            lists::playlist_create_auto,
            lists::playlist_update_auto,
            lists::playlist_refresh,
            lists::playlist_preview,
            lists::set_device_playlists,
            lists::sync_additions,
            list_routes,
            charging_phones,
            aoa_remember,
            aoa_remember_mtp,
            aoa_pair_cancel,
            aoa_decide,
            aoa_setup,
            os_notify,
            os_notify_hide,
            link_phone_link,
            link_aoa,
            read_aoa_marker
        ])
        .build(tauri::generate_context!())
        .expect("Music Take-Out を起動できませんでした")
        .run(|app, event| match event {
            // ウィンドウを閉じても、通知領域に残すなら終わらない（「終了」を選んだときは終わる）。
            // 残さない設定でも、同期中・CD の取り込み中なら中断して、片付け終えるのを待ってから終わる（書きかけのファイルを残さない）。
            tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } if !background::QUITTING.load(Ordering::SeqCst) => {
                let state = app.state::<AppState>();
                if background::stays_in_tray(&state.snapshot().background) {
                    api.prevent_exit();
                } else if state.syncing.load(Ordering::SeqCst)
                    || cd::is_ripping(&app.state::<cd::CdState>())
                {
                    api.prevent_exit();
                    background::quit(app);
                }
            }
            // 終わるときは、MTO Link とのつながりを閉じる（スマホを元に戻し、WinUSB を外す）。
            tauri::RunEvent::Exit => link::links().close_all(),
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_known_values() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
    }
}
