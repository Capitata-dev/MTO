//! 機器にあって PC にないアルバムを探し、PC のライブラリに取り込む。
//!
//! - 探すもの：MTO が入れて PC から消えた曲（機器の記録で分かる）と、手で入れた曲（音楽フォルダーをたどる）。
//!   どちらもフォルダーごとに1枚のアルバムとして扱う。
//! - 取り込むと、曲をライブラリにコピーし、機器の記録に「MTO が入れた曲」として登録し直す。
//!   機器の曲はそのまま使う（同じ場所に置く形なら送り直さない）。アルバムは機器の同期の対象に入れる。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use mto_core::format;
use mto_core::library::{self, AudioFormat, Library};
use mto_core::marker::MARKER_DIR;
use mto_core::settings::{DeviceSettings, Scope, Settings};
use mto_core::storage::{DeviceStorage, split_path};
use mto_core::sync::{self, Manifest, ManifestEntry};
use serde::Serialize;
use tauri::State;

use crate::{AppState, Res, base64, blocking, ensure_library, err, link, rel_key};

/// 機器にあって PC にないアルバム。
#[derive(Serialize, Clone)]
pub struct DeviceOnlyAlbum {
    /// 機器の中のフォルダー（`/` 区切り）。
    key: String,
    title: String,
    artist: String,
    songs: usize,
    bytes: u64,
    format: String,
    /// MTO が変換して入れた曲（元の音質ではない）。
    converted: bool,
    cover: Option<String>,
}

/// 機器の中のフォルダーと、その中の曲（ファイル名と大きさ）。
struct Folder {
    dir: Vec<String>,
    files: Vec<(String, u64)>,
}

/// たどる深さ（音楽フォルダーから）。アーティスト › アルバム › ディスクまで届けば足りる。
const MAX_DEPTH: usize = 5;

fn is_audio(name: &str) -> bool {
    name.rsplit_once('.')
        .and_then(|(_, e)| AudioFormat::from_extension(e))
        .is_some()
}

fn lower(p: &[String]) -> String {
    p.join("/").to_lowercase()
}

/// 音楽フォルダーの下の、曲が入っているフォルダーを集める。
fn walk(storage: &dyn DeviceStorage, dir: &[String], depth: usize, out: &mut Vec<Folder>) {
    let Ok(entries) = storage.list(dir) else {
        return;
    };
    let mut files = Vec::new();
    for e in entries {
        if e.is_dir {
            if depth < MAX_DEPTH && !e.name.starts_with('.') && e.name != MARKER_DIR {
                let mut d = dir.to_vec();
                d.push(e.name);
                walk(storage, &d, depth + 1, out);
            }
        } else if is_audio(&e.name) {
            files.push((e.name, e.size));
        }
    }
    if !files.is_empty() {
        files.sort();
        out.push(Folder {
            dir: dir.to_vec(),
            files,
        });
    }
}

/// 形式の短い名前（拡張子から）。
fn format_name(name: &str) -> String {
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    match AudioFormat::from_extension(ext) {
        Some(AudioFormat::Flac) => "FLAC".into(),
        Some(AudioFormat::Mp3) => "MP3".into(),
        Some(AudioFormat::M4a | AudioFormat::Alac) => "M4A".into(),
        Some(AudioFormat::Aac) => "AAC".into(),
        Some(AudioFormat::Opus) => "Opus".into(),
        Some(AudioFormat::Vorbis) => "Ogg Vorbis".into(),
        Some(AudioFormat::Wav) => "WAV".into(),
        Some(AudioFormat::Aiff) => "AIFF".into(),
        Some(AudioFormat::Dsf | AudioFormat::Dff) => "DSD".into(),
        _ => ext.to_uppercase(),
    }
}

/// 機器の1曲を一時フォルダーに読み出して、タグとジャケットを読む。
fn peek(storage: &dyn DeviceStorage, path: &[String]) -> Option<(library::Track, Option<Vec<u8>>)> {
    let bytes = storage.read_file(path).ok()?;
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mto-peek-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join(path.last()?);
    let r = std::fs::write(&file, &bytes).ok().and_then(|_| {
        let lib = library::scan(&dir);
        let t = lib.tracks.into_iter().next()?;
        let cover = mto_core::covers::embedded_picture(&file);
        Some((t, cover))
    });
    let _ = std::fs::remove_dir_all(&dir);
    r
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

/// 機器の記録を読む（有線だけ。モバイル連携では機器の中をたどれないので扱わない）。
fn open_wired(target: &str) -> Res<(Box<dyn DeviceStorage>, Manifest)> {
    if target.starts_with("phonelink:") {
        return Err(mto_core::msg!(
            "取り込みは USB で接続したときのみ行えます",
            "Importing works only over USB"
        ));
    }
    let storage = link::open(target).map_err(err)?;
    let m = Manifest::load(storage.as_ref()).map_err(err)?;
    Ok((storage, m))
}

/// 機器にあって PC にないアルバムを探す。
fn find(full: &Library, dev: &DeviceSettings, target: &str) -> Res<Vec<DeviceOnlyAlbum>> {
    let (storage, m) = open_wired(target)?;
    let in_lib: HashSet<String> = full.tracks.iter().map(rel_key).collect();
    // ライブラリのアルバム（名前とアーティスト）と、フォルダーの終わり2つ。
    let albums: HashSet<(String, String)> = full
        .albums()
        .into_iter()
        .map(|a| (norm(&a.title), norm(&a.artist)))
        .collect();
    let lib_dirs: HashSet<String> = full
        .tracks
        .iter()
        .filter_map(|t| {
            let p: Vec<String> = t
                .rel_path
                .parent()?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                .collect();
            (p.len() >= 2).then(|| p[p.len() - 2..].join("/"))
        })
        .collect();

    let mut folders = Vec::new();
    walk(
        storage.as_ref(),
        &split_path(&dev.music_dir),
        0,
        &mut folders,
    );

    let mut out = Vec::new();
    for f in folders {
        let mut mto_missing = 0;
        let mut mto_present = 0;
        let mut converted = false;
        for (name, _) in &f.files {
            let mut p = f.dir.clone();
            p.push(name.clone());
            if let Some(e) = m.files.get(&lower(&p)) {
                if in_lib.contains(&e.source) {
                    mto_present += 1;
                } else {
                    mto_missing += 1;
                    converted |= e.variant != "copy";
                }
            }
        }
        let hand = f.files.len() - mto_missing - mto_present;
        // MTO が入れた曲がまだ PC にあるフォルダーは、PC にあるものとして扱う。
        if mto_present > 0 || (mto_missing == 0 && hand == 0) {
            continue;
        }
        // 手で入れた曲だけのフォルダーは、ライブラリに同じ名前のフォルダーがあれば PC にあるとみなす（読み出しを省く）。
        if mto_missing == 0
            && f.dir.len() >= 2
            && lib_dirs.contains(&lower(&f.dir[f.dir.len() - 2..]))
        {
            continue;
        }
        let mut first = f.dir.clone();
        first.push(f.files[0].0.clone());
        let (title, artist, cover) = match peek(storage.as_ref(), &first) {
            Some((t, c)) => (
                t.tags.album.clone(),
                t.tags.album_artist.clone().or(t.tags.artist.clone()),
                c,
            ),
            None => (None, None, None),
        };
        let title = title.unwrap_or_else(|| f.dir.last().cloned().unwrap_or_default());
        let artist = artist.unwrap_or_default();
        // 手で入れた曲は、ライブラリに同じアルバムがあれば PC にある。
        if mto_missing == 0 && albums.contains(&(norm(&title), norm(&artist))) {
            continue;
        }
        out.push(DeviceOnlyAlbum {
            key: f.dir.join("/"),
            title,
            artist,
            songs: f.files.len(),
            bytes: f.files.iter().map(|(_, s)| s).sum(),
            format: format_name(&f.files[0].0),
            converted,
            cover: cover.map(|b| format!("data:image/jpeg;base64,{}", base64(&b))),
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn device_only_albums(
    state: State<'_, AppState>,
    target: String,
    id: String,
) -> Res<Vec<DeviceOnlyAlbum>> {
    let dev = state
        .snapshot()
        .devices
        .get(&id)
        .cloned()
        .ok_or(mto_core::msg!(
            "この機器はまだ登録されていません",
            "This device isn’t set up yet"
        ))?;
    if target.starts_with("phonelink:") {
        return Ok(Vec::new());
    }
    let (full, _) = ensure_library(&state, false).await?;
    blocking(move || find(&full, &dev, &target)).await
}

/// ライブラリの中の置き場所（ライブラリからの相対パス）を決める。
/// MTO が入れた曲は元の場所（拡張子は機器のもの）、手で入れた曲は音楽フォルダーからの場所。
fn library_rel(path: &[String], music_dir: &[String], entry: Option<&ManifestEntry>) -> String {
    let name = path.last().cloned().unwrap_or_default();
    if let Some(e) = entry {
        let ext = name.rsplit_once('.').map(|(_, x)| x).unwrap_or("");
        return match e.source.rsplit_once('.') {
            Some((stem, _)) => format!("{stem}.{ext}"),
            None => e.source.clone(),
        };
    }
    let rest = if path.starts_with(music_dir) {
        &path[music_dir.len()..]
    } else {
        path
    };
    rest.join("/")
}

/// 同じ名前のファイルがあれば「 (2)」を付ける（大きさまで同じなら、同じ曲としてそのまま使う）。
pub(crate) fn free_place(root: &Path, rel: &str, size: u64) -> (String, bool) {
    let p = root.join(rel);
    match std::fs::metadata(&p) {
        Err(_) => (rel.to_string(), false),
        Ok(m) if m.len() == size => (rel.to_string(), true),
        Ok(_) => {
            let (stem, ext) = rel
                .rsplit_once('.')
                .map(|(s, e)| (s.to_string(), format!(".{e}")))
                .unwrap_or((rel.to_string(), String::new()));
            let mut n = 2;
            loop {
                let r = format!("{stem} ({n}){ext}");
                if !root.join(&r).exists() {
                    return (r, false);
                }
                n += 1;
            }
        }
    }
}

/// 取り込んだ1曲（機器の場所と、ライブラリからの相対パス、機器の上の大きさ）。
struct Imported {
    device: Vec<String>,
    rel: String,
    size: u64,
}

/// 曲をライブラリにコピーする。
fn copy_in(
    storage: &dyn DeviceStorage,
    m: &Manifest,
    dev: &DeviceSettings,
    root: &Path,
    keys: &[String],
) -> Res<Vec<Imported>> {
    let music_dir = split_path(&dev.music_dir);
    let mut out = Vec::new();
    for k in keys {
        let dir = split_path(k);
        let entries = storage.list(&dir).map_err(err)?;
        for e in entries
            .into_iter()
            .filter(|e| !e.is_dir && is_audio(&e.name))
        {
            let mut p = dir.clone();
            p.push(e.name.clone());
            let entry = m.files.get(&lower(&p));
            let (rel, same) = free_place(root, &library_rel(&p, &music_dir, entry), e.size);
            if !same {
                let bytes = storage.read_file(&p).map_err(err)?;
                let dest: PathBuf = root.join(&rel);
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent).map_err(err)?;
                }
                std::fs::write(&dest, bytes).map_err(err)?;
            }
            out.push(Imported {
                device: p,
                rel,
                size: e.size,
            });
        }
    }
    Ok(out)
}

/// 取り込んだ曲を、機器の記録に「MTO が入れた曲」として登録する。返り値は取り込んだアルバムの鍵。
fn adopt(
    full: &Library,
    m: &mut Manifest,
    dev: &DeviceSettings,
    imported: &[Imported],
) -> Vec<String> {
    let by_rel: HashMap<String, &library::Track> =
        full.tracks.iter().map(|t| (rel_key(t), t)).collect();
    let cap = dev.kind.capability();
    let preset = dev.preset.preset();
    let mut keys = BTreeMap::new();
    for i in imported {
        let Some(t) = by_rel.get(&i.rel) else {
            continue;
        };
        let d = format::decide_full(t, preset, &cap, dev.info_encoding, dev.upsample);
        m.files.insert(
            lower(&i.device),
            ManifestEntry {
                path: i.device.join("/"),
                source: i.rel.clone(),
                source_size: t.size,
                source_mtime: sync::mtime_secs(t),
                size: i.size,
                variant: d.tag(),
                adopted: true,
            },
        );
        keys.insert(library::album_key(t), ());
    }
    keys.into_keys().collect()
}

#[tauri::command]
pub async fn import_from_device(
    state: State<'_, AppState>,
    target: String,
    id: String,
    keys: Vec<String>,
) -> Res<Settings> {
    if state.syncing.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "同期中は取り込めません",
            "Can’t import while syncing"
        ));
    }
    let settings = state.snapshot();
    let dev = settings.devices.get(&id).cloned().ok_or(mto_core::msg!(
        "この機器はまだ登録されていません",
        "This device isn’t set up yet"
    ))?;
    let root = PathBuf::from(settings.library.clone().ok_or(mto_core::msg!(
        "ライブラリのフォルダーを選択してください",
        "Choose a library folder"
    ))?);
    // 1. 曲をライブラリにコピーする。
    let (t, d, r) = (target.clone(), dev.clone(), root.clone());
    let imported = blocking(move || {
        let (storage, m) = open_wired(&t)?;
        copy_in(storage.as_ref(), &m, &d, &r, &keys)
    })
    .await?;
    // 2. ライブラリを読み直す。
    let (full, _) = ensure_library(&state, true).await?;
    // 3. 機器の記録に登録し直す（機器と PC の控えの両方）。
    let (t, d, i2) = (target.clone(), dev.clone(), id.clone());
    let albums = blocking(move || {
        let (storage, mut m) = open_wired(&t)?;
        let albums = adopt(&full, &mut m, &d, &imported);
        let pc_path = mto_core::pc_manifest::PcManifest::path_for(&i2);
        let mut pc = mto_core::pc_manifest::PcManifest::load(&pc_path)
            .ok()
            .flatten()
            .unwrap_or_default();
        crate::save_manifest(storage.as_ref(), false, &mut pc, &pc_path, &m).map_err(err)?;
        Ok(albums)
    })
    .await?;
    // 4. アルバムを機器の同期の対象に入れる。
    state.update(|s| {
        if let Some(d) = s.devices.get_mut(&id)
            && let Scope::Albums { albums: list } = &mut d.scope
        {
            for k in &albums {
                if !list.contains(k) {
                    list.push(k.clone());
                }
            }
        }
    })
}
