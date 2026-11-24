//! Music Take-Out の画面（Tauri）。画面は `ui/`（React + Fluent UI）、ここはその裏側。
//!
//! 機器の操作（COM / MTP）は、呼ばれるたびに別のスレッドで行う（`spawn_blocking`）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use mto_core::format::{self, Decision};
use mto_core::layout::LayoutOptions;
use mto_core::register::{self, MusicDirCandidate};
use mto_core::settings::{DeviceKind, DeviceSettings, LastSync, PresetName, Settings};
use mto_core::storage::{DeviceStorage, split_path};
use mto_core::sync::{self, Action, Manifest, Progress};
use mto_core::transcode::{Ffmpeg, TranscodeCache};
use mto_core::{library, marker};
use mto_device::targets::{self, TargetInfo};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, State};

struct AppState {
    settings_path: PathBuf,
    settings: Mutex<Settings>,
    /// 同期中は true。同時に2つ走らせない。
    syncing: AtomicBool,
}

impl AppState {
    fn snapshot(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    fn update(&self, f: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
        let mut s = self.settings.lock().unwrap();
        f(&mut s);
        s.save_to(&self.settings_path).map_err(|e| e.to_string())?;
        Ok(s.clone())
    }
}

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// 機器の操作を別のスレッドで行う。
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

#[derive(Serialize)]
struct DeviceView {
    info: TargetInfo,
    /// 目印の ID。まだ登録していなければ None。
    id: Option<String>,
    settings: Option<DeviceSettings>,
}

#[tauri::command]
async fn list_devices(state: State<'_, AppState>) -> Res<Vec<DeviceView>> {
    let settings = state.snapshot();
    blocking(move || {
        let mut out = Vec::new();
        for info in targets::list_targets() {
            let id = targets::open(&info.target)
                .ok()
                .and_then(|s| marker::read_marker(s.as_ref()).ok().flatten())
                .map(|m| m.id);
            let settings = id.as_ref().and_then(|i| settings.devices.get(i).cloned());
            out.push(DeviceView { info, id, settings });
        }
        Ok(out)
    })
    .await
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.snapshot()
}

#[tauri::command]
fn set_library(state: State<'_, AppState>, path: String) -> Res<Settings> {
    state.update(|s| s.library = Some(path))
}

#[tauri::command]
fn set_ffmpeg(state: State<'_, AppState>, path: Option<String>) -> Res<Settings> {
    state.update(|s| s.ffmpeg = path)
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
    let keep_last = state
        .snapshot()
        .devices
        .get(&id)
        .and_then(|d| d.last_sync.clone());
    state.update(|s| {
        s.devices.insert(
            id.clone(),
            DeviceSettings {
                last_sync: settings.last_sync.or(keep_last),
                ..settings
            },
        );
    })?;
    Ok(id)
}

#[derive(Serialize, Default)]
struct PlanView {
    library_songs: usize,
    copy: usize,
    update: usize,
    adopt: usize,
    skip: usize,
    conflict: usize,
    orphans: usize,
    to_encode: usize,
    bytes: u64,
    free_bytes: Option<u64>,
    /// 手で入れたファイルがあって飛ばす曲（先頭 50 件）。
    conflicts: Vec<String>,
    /// 変換して送る曲（先頭 50 件）: (元の曲, 変換)。
    encodes: Vec<(String, String)>,
    /// FFmpeg が要るのに見つからないときの知らせ。
    ffmpeg_missing: Option<String>,
}

struct Prepared {
    lib: library::Library,
    storage: Box<dyn DeviceStorage>,
    manifest: Manifest,
    plan: sync::Plan,
}

fn prepare(settings: &Settings, target: &str, id: &str) -> Res<Prepared> {
    let library_dir = settings
        .library
        .clone()
        .ok_or("ライブラリのフォルダを選んでください")?;
    let dev = settings
        .devices
        .get(id)
        .ok_or("この機器はまだ登録されていません")?
        .clone();
    let lib = library::scan(Path::new(&library_dir));
    let storage = targets::open(target).map_err(err)?;
    let manifest = Manifest::load(storage.as_ref()).map_err(err)?;
    let cap = dev.kind.capability();
    let preset = dev.preset.preset();
    let plan = sync::plan(
        &lib,
        storage.as_ref(),
        &manifest,
        &split_path(&dev.music_dir),
        &LayoutOptions::default(),
        |t| format::decide_with(t, preset, &cap, dev.info_encoding),
    )
    .map_err(err)?;
    Ok(Prepared {
        lib,
        storage,
        manifest,
        plan,
    })
}

fn find_ffmpeg(settings: &Settings) -> Result<Ffmpeg, String> {
    Ffmpeg::find(settings.ffmpeg.as_deref().map(Path::new)).map_err(err)
}

#[tauri::command]
async fn plan_sync(state: State<'_, AppState>, target: String, id: String) -> Res<PlanView> {
    let settings = state.snapshot();
    blocking(move || {
        let p = prepare(&settings, &target, &id)?;
        let to_encode = p.plan.to_encode();
        let sending = |i: &&sync::PlannedTrack| matches!(i.action, Action::Copy | Action::Update);
        Ok(PlanView {
            library_songs: p.lib.tracks.len(),
            copy: p.plan.count(&Action::Copy),
            update: p.plan.count(&Action::Update),
            adopt: p.plan.count(&Action::Adopt),
            skip: p.plan.count(&Action::Skip),
            conflict: p.plan.count(&Action::Conflict),
            orphans: p.plan.orphans.len(),
            to_encode,
            bytes: p.plan.bytes_to_send(&p.lib),
            free_bytes: p.storage.free_bytes(),
            conflicts: p
                .plan
                .items
                .iter()
                .filter(|i| i.action == Action::Conflict)
                .take(50)
                .map(|i| i.dest.join("/"))
                .collect(),
            encodes: p
                .plan
                .items
                .iter()
                .filter(sending)
                .filter_map(|i| match &i.decision {
                    Decision::Encode(e) => Some((
                        p.lib.tracks[i.track]
                            .rel_path
                            .to_string_lossy()
                            .replace('\\', "/"),
                        e.tag(),
                    )),
                    Decision::Copy | Decision::Retag(_) => None,
                })
                .take(50)
                .collect(),
            ffmpeg_missing: if to_encode > 0 {
                find_ffmpeg(&settings).err()
            } else {
                None
            },
        })
    })
    .await
}

#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum ProgressEvent {
    Start {
        index: usize,
        total: usize,
        dest: String,
        bytes: u64,
    },
    Encoding {
        index: usize,
        total: usize,
        tag: String,
    },
    Done {
        index: usize,
        total: usize,
    },
    Failed {
        index: usize,
        total: usize,
        error: String,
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
    let settings = state.snapshot();
    let result = blocking(move || {
        let mut p = prepare(&settings, &target, &id)?;
        let cache = if p.plan.to_encode() > 0 {
            Some(
                TranscodeCache::new(TranscodeCache::default_dir(), find_ffmpeg(&settings)?)
                    .map_err(err)?,
            )
        } else {
            None
        };
        let out = sync::execute(
            &p.lib,
            p.storage.as_ref(),
            &mut p.manifest,
            &p.plan,
            cache.as_ref(),
            |ev| {
                let e = match ev {
                    Progress::Start {
                        index,
                        total,
                        dest,
                        bytes,
                    } => ProgressEvent::Start {
                        index,
                        total,
                        dest: dest.join("/"),
                        bytes,
                    },
                    Progress::Encoding { index, total, tag } => {
                        ProgressEvent::Encoding { index, total, tag }
                    }
                    Progress::Done { index, total } => ProgressEvent::Done { index, total },
                    Progress::Failed {
                        index,
                        total,
                        error,
                    } => ProgressEvent::Failed {
                        index,
                        total,
                        error,
                    },
                };
                let _ = app.emit("sync-progress", e);
            },
        )
        .map_err(err)?;
        Ok((id, out))
    })
    .await;
    state.syncing.store(false, Ordering::SeqCst);
    let (id, out) = result?;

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
    })
}

/// 画面の選択肢に出す、機器の種類とプリセット（表示名は画面側で持つ）。
#[derive(Serialize)]
struct Choices {
    kinds: Vec<DeviceKind>,
    presets: Vec<PresetName>,
}

#[tauri::command]
fn choices() -> Choices {
    Choices {
        kinds: vec![
            DeviceKind::Android,
            DeviceKind::Dap,
            DeviceKind::DapDsd,
            DeviceKind::Mp3Player,
        ],
        presets: vec![
            PresetName::Original,
            PresetName::Flac,
            PresetName::Mp3,
            PresetName::Opus,
        ],
    }
}

fn main() {
    let settings_path = Settings::default_path();
    let settings = Settings::load_from(&settings_path).unwrap_or_default();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            settings_path,
            settings: Mutex::new(settings),
            syncing: AtomicBool::new(false),
        })
        .invoke_handler(tauri::generate_handler![
            list_devices,
            get_settings,
            set_library,
            set_ffmpeg,
            music_dirs,
            register_device,
            plan_sync,
            start_sync,
            choices
        ])
        .run(tauri::generate_context!())
        .expect("Music Take-Out を起動できませんでした");
}
