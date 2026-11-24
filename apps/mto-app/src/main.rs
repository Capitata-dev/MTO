//! Music Take-Out の画面（Tauri）。画面は `ui/`（React）、ここはその裏側。
//!
//! 機器の操作（COM / MTP）とライブラリの読み込みは、呼ばれるたびに別のスレッドで行う（`spawn_blocking`）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use mto_core::covers::{self, CoverCache};
use mto_core::format::{self, Decision};
use mto_core::layout::LayoutOptions;
use mto_core::library::{self, AlbumInfo, Library};
use mto_core::marker;
use mto_core::register::{self, MusicDirCandidate};
use mto_core::settings::{
    DeviceKind, DeviceSettings, LastSync, PresetName, Scope, SeenInfo, Settings,
};
use mto_core::storage::{DeviceStorage, split_path};
use mto_core::sync::{self, Action, Manifest, Progress};
use mto_core::transcode::{Ffmpeg, TranscodeCache};
use mto_device::targets::{self, TargetInfo};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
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

/// 読み込んだライブラリ（同じフォルダなら使い回す）。
struct LoadedLibrary {
    root: String,
    lib: Arc<Library>,
    albums: Arc<Vec<AlbumInfo>>,
}

struct AppState {
    settings_path: PathBuf,
    settings: Mutex<Settings>,
    library: Mutex<Option<LoadedLibrary>>,
    covers: Option<Arc<CoverCache>>,
    /// 同期中は true。同時に2つ走らせない。
    syncing: AtomicBool,
    /// 中断の合図。
    cancel: Arc<AtomicBool>,
}

impl AppState {
    fn snapshot(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    fn update(&self, f: impl FnOnce(&mut Settings)) -> Res<Settings> {
        let mut s = self.settings.lock().unwrap();
        f(&mut s);
        s.save_to(&self.settings_path).map_err(err)?;
        Ok(s.clone())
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
    if !force && let Some(l) = state.cached_library() {
        return Ok(l);
    }
    let root = state
        .snapshot()
        .library
        .ok_or("ライブラリのフォルダを選んでください")?;
    let r = root.clone();
    let (lib, albums) = blocking(move || {
        let lib = library::scan(Path::new(&r));
        let albums = lib.albums();
        Ok((Arc::new(lib), Arc::new(albums)))
    })
    .await?;
    *state.library.lock().unwrap() = Some(LoadedLibrary {
        root,
        lib: lib.clone(),
        albums: albums.clone(),
    });
    Ok((lib, albums))
}

// ---- 設定 ----

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.snapshot()
}

#[tauri::command]
fn set_library(state: State<'_, AppState>, path: String) -> Res<Settings> {
    *state.library.lock().unwrap() = None;
    state.update(|s| s.library = Some(path))
}

#[tauri::command]
fn set_ffmpeg(state: State<'_, AppState>, path: Option<String>) -> Res<Settings> {
    state.update(|s| s.ffmpeg = path)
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
}

#[derive(Serialize)]
struct LibraryView {
    root: String,
    songs: usize,
    albums: Vec<AlbumView>,
    unreadable: usize,
}

#[tauri::command]
async fn load_library(state: State<'_, AppState>, force: bool) -> Res<LibraryView> {
    let (lib, albums) = ensure_library(&state, force).await?;
    Ok(LibraryView {
        root: lib.root.to_string_lossy().into_owned(),
        songs: lib.tracks.len(),
        unreadable: lib.errors.len(),
        albums: albums
            .iter()
            .map(|a| AlbumView {
                key: a.key.clone(),
                title: a.title.clone(),
                artist: a.artist.clone(),
                year: a.year.clone(),
                tracks: a.tracks,
                bytes: a.bytes,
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

// ---- 機器 ----

#[derive(Serialize)]
struct DeviceView {
    /// 目印の ID。まだ登録していなければ None。
    id: Option<String>,
    /// つながっているときの様子。つながっていなければ None。
    info: Option<TargetInfo>,
    settings: Option<DeviceSettings>,
    connected: bool,
}

#[tauri::command]
async fn list_devices(state: State<'_, AppState>) -> Res<Vec<DeviceView>> {
    let settings = state.snapshot();
    let found = blocking(move || {
        let mut out = Vec::new();
        for info in targets::list_targets() {
            let id = targets::open(&info.target)
                .ok()
                .and_then(|s| marker::read_marker(s.as_ref()).ok().flatten())
                .map(|m| m.id);
            out.push((info, id));
        }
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
    // つながっている登録済みの機器は、見えた様子を覚えておく（つないでいないときの表示用）。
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
                    });
                }
            }
        });
    }
    Ok(views)
}

#[tauri::command]
async fn music_dirs(target: String) -> Res<Vec<MusicDirCandidate>> {
    blocking(move || {
        let s = targets::open(&target).map_err(err)?;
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
    let id = blocking(move || {
        let s = targets::open(&target).map_err(err)?;
        marker::ensure_marker(s.as_ref())
            .map(|(m, _)| m.id)
            .map_err(err)
    })
    .await?;
    let keep = state.snapshot().devices.get(&id).cloned();
    state.update(|s| {
        s.devices.insert(
            id.clone(),
            DeviceSettings {
                last_sync: settings
                    .last_sync
                    .clone()
                    .or(keep.as_ref().and_then(|k| k.last_sync.clone())),
                last_seen: keep.and_then(|k| k.last_seen),
                ..settings
            },
        );
    })?;
    Ok(id)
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
            *d = DeviceSettings {
                last_sync: keep_sync,
                last_seen: keep_seen,
                ..settings
            };
        }
    })
}

/// 「今後聞かない」。
#[tauri::command]
fn ignore_device(state: State<'_, AppState>, stable_id: String) -> Res<Settings> {
    state.update(|s| {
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
    /// アルバムの鍵 → `in`（入っている）/ `add`（次の同期で入れる）/ `kept`（範囲外だが入っている）/ `out`
    album_states: BTreeMap<String, &'static str>,
    ffmpeg_missing: Option<String>,
}

struct Prepared {
    lib: Library,
    storage: Box<dyn DeviceStorage>,
    manifest: Manifest,
    plan: sync::Plan,
}

fn prepare(full: &Library, dev: &DeviceSettings, target: &str) -> Res<Prepared> {
    let lib = full.subset(|t| dev.scope.includes(&library::album_key(t)));
    let storage = targets::open(target).map_err(err)?;
    let manifest = Manifest::load(storage.as_ref()).map_err(err)?;
    let cap = dev.kind.capability();
    let preset = dev.preset.preset();
    let info = dev.info_encoding;
    let plan = sync::plan(
        &lib,
        storage.as_ref(),
        &manifest,
        &split_path(&dev.music_dir),
        &LayoutOptions::default(),
        |t| format::decide_with(t, preset, &cap, info),
    )
    .map_err(err)?;
    Ok(Prepared {
        lib,
        storage,
        manifest,
        plan,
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
    let dev = settings
        .devices
        .get(&id)
        .cloned()
        .ok_or("この機器はまだ登録されていません")?;
    let (full, albums) = ensure_library(&state, false).await?;
    let st = blocking(move || {
        let p = prepare(&full, &dev, &target)?;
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

        let to_encode = p.plan.to_encode();
        Ok(DeviceStatus {
            total_bytes: total,
            free_bytes: free,
            mto_bytes,
            mto_tracks,
            other_bytes: used.saturating_sub(mto_bytes),
            next_tracks,
            next_bytes: p.plan.bytes_to_send(&p.lib),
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
    let _ = state.update(|s| {
        if let Some(d) = s.devices.get_mut(&id)
            && let Some(seen) = d.last_seen.as_mut()
        {
            seen.mto_bytes = mb;
            seen.mto_tracks = mt;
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
    /// 1曲を送り終えた（失敗も含む）。
    Finished {
        index: usize,
        total: usize,
        album: String,
        ok: bool,
        error: Option<String>,
    },
}

#[derive(Serialize)]
struct OutcomeView {
    copied: usize,
    adopted: usize,
    encoded: usize,
    replaced: usize,
    bytes: u64,
    failed: Vec<(String, String)>,
    cancelled: bool,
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

#[tauri::command]
fn cancel_sync(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn start_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    target: String,
    id: String,
) -> Res<OutcomeView> {
    if state.syncing.swap(true, Ordering::SeqCst) {
        return Err("ほかの同期が動いています".into());
    }
    state.cancel.store(false, Ordering::SeqCst);
    let settings = state.snapshot();
    let result: Res<sync::Outcome> = async {
        let dev = settings
            .devices
            .get(&id)
            .cloned()
            .ok_or("この機器はまだ登録されていません")?;
        let (full, _) = ensure_library(&state, false).await?;
        let cancel = state.cancel.clone();
        blocking(move || {
            let mut p = prepare(&full, &dev, &target)?;
            let cache = if p.plan.to_encode() > 0 {
                Some(
                    TranscodeCache::new(TranscodeCache::default_dir(), find_ffmpeg(&settings)?)
                        .map_err(err)?,
                )
            } else {
                None
            };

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
            let _ = app.emit(
                "sync",
                SyncEvent::Started {
                    albums: rows,
                    total_tracks,
                    total_bytes: p.plan.bytes_to_send(&p.lib),
                },
            );

            let tracks = p.lib.tracks.clone();
            let mut current_album = String::new();
            let out = sync::execute_cancellable(
                &p.lib,
                p.storage.as_ref(),
                &mut p.manifest,
                &p.plan,
                cache.as_ref(),
                &|| cancel.load(Ordering::SeqCst),
                |ev| {
                    let e = match ev {
                        Progress::Start {
                            index,
                            total,
                            track,
                            bytes,
                            ..
                        } => {
                            let t = &tracks[track];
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
                        Progress::Done { index, total } => SyncEvent::Finished {
                            index,
                            total,
                            album: current_album.clone(),
                            ok: true,
                            error: None,
                        },
                        Progress::Failed {
                            index,
                            total,
                            error,
                        } => SyncEvent::Finished {
                            index,
                            total,
                            album: current_album.clone(),
                            ok: false,
                            error: Some(error),
                        },
                    };
                    let _ = app.emit("sync", e);
                },
            )
            .map_err(err)?;
            Ok(out)
        })
        .await
    }
    .await;
    state.syncing.store(false, Ordering::SeqCst);
    let out = result?;

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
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
        bytes: out.bytes,
        failed: out
            .failed
            .into_iter()
            .map(|(p, e)| (p.join("/"), e))
            .collect(),
        cancelled: out.cancelled,
    })
}

fn main() {
    let settings_path = Settings::default_path();
    let settings = Settings::load_from(&settings_path).unwrap_or_default();
    let covers = CoverCache::new(covers::default_dir(), 360)
        .ok()
        .map(Arc::new);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                fit_to_screen(&window);
                let _ = window.show();
            }
            Ok(())
        })
        .manage(AppState {
            settings_path,
            settings: Mutex::new(settings),
            library: Mutex::new(None),
            covers,
            syncing: AtomicBool::new(false),
            cancel: Arc::new(AtomicBool::new(false)),
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            set_library,
            set_ffmpeg,
            load_library,
            album_cover,
            list_devices,
            music_dirs,
            register_device,
            update_device,
            ignore_device,
            set_album_included,
            set_scope,
            device_status,
            estimate_presets,
            cancel_sync,
            start_sync
        ])
        .run(tauri::generate_context!())
        .expect("Music Take-Out を起動できませんでした");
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
