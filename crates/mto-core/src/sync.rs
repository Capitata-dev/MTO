//! 足りない曲だけを機器に送る、いちばん基本の同期（形式の変換はまだしない）。
//!
//! 安全のための決まり（docs/device-registration.md）:
//! - MTO が消したり上書きしたりしてよいのは、MTO が入れたと記録している曲だけ。
//! - 記録は機器の `.mto/manifest.json` に置く。機器と一緒に持ち運べるので、別の PC からでも分かる。
//! - ライブラリから消えた曲も、今は機器から消さない（一覧に出すだけ）。

use crate::format::{self, Decision};
use crate::layout::LayoutOptions;
use crate::library::{self, Library, Track};
use crate::marker::MARKER_DIR;
use crate::storage::{AlbumReport, DeviceStorage, SyncReport};
use crate::transcode::TranscodeCache;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::time::UNIX_EPOCH;

pub const MANIFEST_FILE: &str = "manifest.json";

/// MTO が機器に入れた1曲の記録。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    /// 保存領域のいちばん上からのパス（`/` 区切り）。
    pub path: String,
    /// 元の曲の、ライブラリからの相対パス（`/` 区切り）。
    pub source: String,
    /// 元の曲の大きさと更新日時。変わっていたら送り直す。
    pub source_size: u64,
    pub source_mtime: u64,
    /// 機器に置いたファイルの大きさ。
    pub size: u64,
    /// 送り方の印（`copy` や `flac-24bit-176400hz`）。変われば送り直す。
    #[serde(default = "copy_variant")]
    pub variant: String,
    /// 機器から取り込んだ曲（機器にあったものを MTO の管理に入れた）。フォルダーの分け方に合わなくても、今の場所のまま使う。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adopted: bool,
}

fn copy_variant() -> String {
    "copy".into()
}

/// `.mto/manifest.json` の中身。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    /// 小文字にした機器のパス → 記録。
    pub files: BTreeMap<String, ManifestEntry>,
}

fn manifest_path() -> Vec<String> {
    vec![MARKER_DIR.into(), MANIFEST_FILE.into()]
}

fn key(p: &[String]) -> String {
    p.iter()
        .map(|s| s.to_lowercase())
        .collect::<Vec<_>>()
        .join("/")
}

impl Manifest {
    pub fn load(storage: &dyn DeviceStorage) -> io::Result<Self> {
        match storage.read_file(&manifest_path()) {
            // 壊れていたら空として扱う。そのときは MTO の曲も「MTO が入れていない」扱いになり、上書きしない側に倒れる。
            Ok(b) => Ok(serde_json::from_slice(&b).unwrap_or_default()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, storage: &dyn DeviceStorage) -> io::Result<()> {
        storage.create_dir_all(&[MARKER_DIR.into()])?;
        let mut m = self.clone();
        m.version = 1;
        let json = serde_json::to_vec_pretty(&m).map_err(io::Error::other)?;
        storage.write_bytes(&manifest_path(), &json)
    }

    pub fn get(&self, p: &[String]) -> Option<&ManifestEntry> {
        self.files.get(&key(p))
    }
}

/// 1曲をどうするか。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// 機器にないので送る。
    Copy,
    /// MTO が前に入れた曲だが、元の曲が変わったので送り直す。
    Update,
    /// 書きかけで止まった曲など、MTO が置くはずの場所に同じ大きさのファイルがある。記録だけ足す。
    Adopt,
    /// もう入っている。
    Skip,
    /// MTO が入れていないファイルが同じ場所にある。上書きしない。
    Conflict,
}

#[derive(Debug, Clone)]
pub struct PlannedTrack {
    /// `Library::tracks` の番号。
    pub track: usize,
    /// 保存領域のいちばん上からのパス。
    pub dest: Vec<String>,
    pub action: Action,
    /// そのまま送るか、何に変換するか。
    pub decision: Decision,
    /// 同じ曲を MTO が前に別の名前で入れていたもの（形式や並べ方が変わった）。送ったあと消す。
    pub replaces: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub items: Vec<PlannedTrack>,
    /// MTO が入れたが、今のライブラリには無い曲（消さない）。
    pub orphans: Vec<ManifestEntry>,
    /// MTO が入れたが、同期の対象から外した曲（同期のときに消す）。`mark_removals` で分ける。
    pub remove: Vec<ManifestEntry>,
    /// 機器の中の音楽フォルダ。曲を消して空になったフォルダは、ここまで遡って消す（ここは消さない）。
    pub music_dir: Vec<String>,
}

impl Plan {
    /// 対象に入っていない曲のうち、元の曲がまだライブラリにあるもの（＝対象から外した曲）を、
    /// 消すものに移す。ライブラリから無くなった曲は消さずに残す。
    pub fn mark_removals(&mut self, in_library: impl Fn(&str) -> bool) {
        let (remove, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut self.orphans)
            .into_iter()
            .partition(|e| in_library(&e.source));
        self.orphans = keep;
        self.remove = remove;
    }

    /// 消す曲の大きさ（機器の上の）。
    pub fn bytes_to_remove(&self) -> u64 {
        self.remove.iter().map(|e| e.size).sum()
    }

    pub fn count(&self, a: &Action) -> usize {
        self.items.iter().filter(|i| &i.action == a).count()
    }

    /// これから送るバイト数。
    pub fn bytes_to_send(&self, lib: &Library) -> u64 {
        self.items
            .iter()
            .filter(|i| matches!(i.action, Action::Copy | Action::Update))
            .map(|i| format::estimate_size(&lib.tracks[i.track], &i.decision))
            .sum()
    }

    /// 変換して送る曲の数。
    pub fn to_encode(&self) -> usize {
        self.items
            .iter()
            .filter(|i| {
                matches!(i.action, Action::Copy | Action::Update)
                    && matches!(i.decision, Decision::Encode(_))
            })
            .count()
    }
}

pub fn mtime_secs(t: &Track) -> u64 {
    t.modified
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn source_rel(t: &Track) -> String {
    t.rel_path.to_string_lossy().replace('\\', "/")
}

/// 同期の計画を立てる。機器には何も書かない。
///
/// `music_dir`: 機器の中の音楽フォルダ（保存領域のいちばん上からのパス）。空ならいちばん上。
/// `decide`: 曲ごとの送り方（`format::decide` に機器のプリセットと能力を渡したもの）。
pub fn plan(
    lib: &Library,
    storage: &dyn DeviceStorage,
    manifest: &Manifest,
    music_dir: &[String],
    opts: &LayoutOptions,
    decide: impl Fn(&Track) -> Decision,
) -> io::Result<Plan> {
    let decisions: Vec<Decision> = lib.tracks.iter().map(&decide).collect();
    let exts: Vec<&str> = lib
        .tracks
        .iter()
        .zip(&decisions)
        .map(|(t, d)| d.extension(t))
        .collect();
    let rel_paths = library::device_paths_with(&lib.tracks, opts, &exts);
    let mut used = HashSet::new();
    let mut plan = Plan {
        music_dir: music_dir.to_vec(),
        ..Plan::default()
    };
    // 元の曲 → MTO が前に入れた場所（小文字のパス）。
    let mut by_source: std::collections::HashMap<&str, Vec<&String>> =
        std::collections::HashMap::new();
    for (k, e) in &manifest.files {
        by_source.entry(e.source.as_str()).or_default().push(k);
    }

    for (i, ((track, rel), decision)) in lib
        .tracks
        .iter()
        .zip(rel_paths)
        .zip(decisions.iter().cloned())
        .enumerate()
    {
        let mut dest: Vec<String> = music_dir.iter().cloned().chain(rel).collect();
        // ライブラリの中で置き場所がぶつかったら「 (2)」を付けて分ける。
        if !used.insert(key(&dest)) {
            let name = dest.pop().unwrap_or_default();
            let (stem, ext) = name
                .rsplit_once('.')
                .map(|(s, e)| (s.to_string(), format!(".{e}")))
                .unwrap_or((name, String::new()));
            let mut n = 2;
            loop {
                let mut d = dest.clone();
                d.push(format!("{stem} ({n}){ext}"));
                if used.insert(key(&d)) {
                    dest = d;
                    break;
                }
                n += 1;
            }
        }

        // 機器から取り込んだ曲は、元の曲が変わっていなければ今の場所のまま使う。
        if let Some(e) = by_source.get(source_rel(track).as_str()).and_then(|ks| {
            ks.iter().map(|k| &manifest.files[*k]).find(|e| {
                e.adopted
                    && e.source_size == track.size
                    && e.source_mtime == mtime_secs(track)
                    && e.variant == decision.tag()
            })
        }) {
            let here = crate::storage::split_path(&e.path);
            used.insert(key(&here));
            plan.items.push(PlannedTrack {
                track: i,
                action: if storage.exists(&here)? {
                    Action::Skip
                } else {
                    Action::Copy
                },
                dest: here,
                decision,
                replaces: Vec::new(),
            });
            continue;
        }

        // 同じ曲が前に別の場所（別の拡張子など）に入っていれば、それを置き換える。
        let dest_key = key(&dest);
        let replaces: Vec<String> = by_source
            .get(source_rel(track).as_str())
            .map(|ks| {
                ks.iter()
                    .filter(|k| ***k != dest_key)
                    .map(|k| manifest.files[*k].path.clone())
                    .collect()
            })
            .unwrap_or_default();

        let action = match manifest.get(&dest) {
            Some(e)
                if e.source_size == track.size
                    && e.source_mtime == mtime_secs(track)
                    && e.variant == decision.tag() =>
            {
                if storage.exists(&dest)? {
                    Action::Skip
                } else {
                    Action::Copy
                }
            }
            Some(_) => Action::Update,
            None if !replaces.is_empty() => match file_size(storage, &dest)? {
                None => Action::Update,
                Some(_) => Action::Conflict,
            },
            None => match file_size(storage, &dest)? {
                None => Action::Copy,
                // 記録だけ抜けた曲を引き取るのは、そのまま送る曲で大きさが同じときだけ。
                Some(s) if s == track.size && decision == Decision::Copy => Action::Adopt,
                Some(_) => Action::Conflict,
            },
        };
        plan.items.push(PlannedTrack {
            track: i,
            dest,
            action,
            decision,
            replaces,
        });
    }

    let mut planned: HashSet<String> = plan.items.iter().map(|p| key(&p.dest)).collect();
    // 置き換える予定の古いファイルは「ライブラリに無くなった曲」に数えない。
    for p in &plan.items {
        for r in &p.replaces {
            planned.insert(r.to_lowercase());
        }
    }
    plan.orphans = manifest
        .files
        .iter()
        .filter(|(k, _)| !planned.contains(*k))
        .map(|(_, e)| e.clone())
        .collect();
    Ok(plan)
}

fn file_size(storage: &dyn DeviceStorage, p: &[String]) -> io::Result<Option<u64>> {
    let Some((name, dir)) = p.split_last() else {
        return Ok(None);
    };
    match storage.list(dir) {
        Ok(es) => Ok(es
            .into_iter()
            .find(|e| !e.is_dir && e.name.eq_ignore_ascii_case(name))
            .map(|e| e.size)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// 進み具合の知らせ。
#[derive(Debug, Clone)]
pub enum Progress<'a> {
    Start {
        index: usize,
        total: usize,
        /// `Library::tracks` の番号（どのアルバムの曲かを画面で引くため）。
        track: usize,
        dest: &'a [String],
        /// 送る量の見込み（Plan::bytes_to_send と同じ数え方。機器にもうある曲は 0）。
        bytes: u64,
    },
    /// 変換を始める（キャッシュになかったとき）。
    Encoding {
        index: usize,
        total: usize,
        tag: String,
    },
    /// 送っている曲の、書き進めた量（その曲の頭からのバイト数）。
    Bytes {
        index: usize,
        total: usize,
        done: u64,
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

#[derive(Debug, Default)]
pub struct Outcome {
    pub copied: usize,
    pub adopted: usize,
    pub failed: Vec<(Vec<String>, String)>,
    pub bytes: u64,
    /// 今回変換した曲の数（キャッシュから使ったものは数えない）。
    pub encoded: usize,
    /// 形式や並べ方が変わって、古いファイルを消した数。
    pub replaced: usize,
    /// 同期の対象から外して消した曲の数。
    pub removed: usize,
    /// 途中で中断したか。
    pub cancelled: bool,
}

/// 同期の進み具合を、機器に知らせる形（`SyncReport`）にまとめる。`execute_with` の知らせを渡していく。
pub struct Reporter {
    albums: Vec<AlbumReport>,
    /// `Library::tracks` の番号 → `albums` の番号。
    album_of: HashMap<usize, usize>,
    current: Option<usize>,
    done: usize,
    total: usize,
    started: std::time::Instant,
}

impl Reporter {
    /// 計画のうち、送る曲（`execute_with` が扱う曲）からアルバムの一覧を作る。
    pub fn new(lib: &Library, plan: &Plan) -> Self {
        let mut albums: Vec<AlbumReport> = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        let mut album_of = HashMap::new();
        let mut total = 0;
        for i in plan
            .items
            .iter()
            .filter(|i| matches!(i.action, Action::Copy | Action::Update | Action::Adopt))
        {
            total += 1;
            let key = library::album_key(&lib.tracks[i.track]);
            let n = match keys.iter().position(|k| *k == key) {
                Some(n) => n,
                None => {
                    let (artist, title) = key.split_once('/').unwrap_or((&key, ""));
                    albums.push(AlbumReport {
                        title: title.to_string(),
                        artist: artist.to_string(),
                        songs: 0,
                        sent: 0,
                    });
                    keys.push(key);
                    albums.len() - 1
                }
            };
            albums[n].songs += 1;
            album_of.insert(i.track, n);
        }
        Self {
            albums,
            album_of,
            current: None,
            done: 0,
            total,
            started: std::time::Instant::now(),
        }
    }

    /// 知らせを 1 つ受け取る。機器に知らせるときだけ（曲の始まりと終わり）返す。
    pub fn on(&mut self, p: &Progress<'_>) -> Option<SyncReport> {
        match p {
            Progress::Start { track, .. } => self.current = self.album_of.get(track).copied(),
            Progress::Done { .. } => {
                if let Some(n) = self.current {
                    self.albums[n].sent += 1;
                }
                self.done += 1;
            }
            Progress::Failed { .. } => self.done += 1,
            Progress::Encoding { .. } | Progress::Bytes { .. } => return None,
        }
        Some(self.syncing())
    }

    /// 今の進み具合。
    pub fn syncing(&self) -> SyncReport {
        // 残りは、ここまでの 1 曲あたりの時間から見込む。2 曲送るまでは出さない。
        let left_secs = (self.done >= 2).then(|| {
            let per = self.started.elapsed().as_secs_f64() / self.done as f64;
            (per * (self.total - self.done.min(self.total)) as f64).round() as u64
        });
        SyncReport::Syncing {
            done: self.done,
            total: self.total,
            left_secs,
            albums: self.albums.clone(),
        }
    }

    /// 終わったときの知らせ。
    pub fn finish(&self, out: &Outcome) -> SyncReport {
        if out.cancelled {
            return SyncReport::Canceled {
                done: self.done,
                total: self.total,
            };
        }
        SyncReport::Done {
            added: out.copied,
            removed: out.removed,
            bytes: out.bytes,
            albums: self.albums.iter().filter(|a| a.sent > 0).cloned().collect(),
        }
    }
}

/// 何曲ごとに記録を書き出すか。途中で抜かれても、書き出した分までは覚えている。
const SAVE_EVERY: usize = 10;

/// 計画どおりに送る。1曲失敗しても残りは続ける。
/// 変換する曲があるときは `cache` が要る（なければその曲は失敗として数える）。
pub fn execute(
    lib: &Library,
    storage: &dyn DeviceStorage,
    manifest: &mut Manifest,
    plan: &Plan,
    cache: Option<&TranscodeCache>,
    on_progress: impl FnMut(Progress<'_>),
) -> io::Result<Outcome> {
    execute_cancellable(lib, storage, manifest, plan, cache, &|| false, on_progress)
}

/// `execute` の、途中で止められる版。`cancel` が true を返したら、次の曲に進まずに止める。
/// 送り終えた曲は記録に残すので、次回は続きから送る。
pub fn execute_cancellable(
    lib: &Library,
    storage: &dyn DeviceStorage,
    manifest: &mut Manifest,
    plan: &Plan,
    cache: Option<&TranscodeCache>,
    cancel: &dyn Fn() -> bool,
    on_progress: impl FnMut(Progress<'_>),
) -> io::Result<Outcome> {
    execute_with(
        lib,
        storage,
        manifest,
        plan,
        cache,
        cancel,
        &mut |m: &Manifest| m.save(storage),
        on_progress,
    )
}

/// `execute_cancellable` の、記録の書き先を選べる版。
/// モバイル連携では機器の `.mto` に書けないので、PC 側の控えに書く（`pc_manifest`）。
#[allow(clippy::too_many_arguments)]
pub fn execute_with(
    lib: &Library,
    storage: &dyn DeviceStorage,
    manifest: &mut Manifest,
    plan: &Plan,
    cache: Option<&TranscodeCache>,
    cancel: &dyn Fn() -> bool,
    save: &mut dyn FnMut(&Manifest) -> io::Result<()>,
    mut on_progress: impl FnMut(Progress<'_>),
) -> io::Result<Outcome> {
    let mut out = Outcome::default();
    let work: Vec<_> = plan
        .items
        .iter()
        .filter(|p| matches!(p.action, Action::Copy | Action::Update | Action::Adopt))
        .collect();
    let total = work.len();
    let mut since_save = 0;
    // 消したファイル。あとで、空になったフォルダを片付ける。
    let mut emptied: Vec<Vec<String>> = Vec::new();
    remove_partial_files(storage, plan);

    for (index, item) in work.into_iter().enumerate() {
        if cancel() {
            out.cancelled = true;
            break;
        }
        let track = &lib.tracks[item.track];
        on_progress(Progress::Start {
            index,
            total,
            track: item.track,
            dest: &item.dest,
            // 全体の量（`bytes_to_send`）と同じ数え方にする。元の大きさで足すと、変換して小さくなる曲や
            // 機器にもうある曲（Adopt）の分だけ全体を超え、曲が残っているのに 100% になる。
            bytes: if item.action == Action::Adopt {
                0
            } else {
                format::estimate_size(track, &item.decision)
            },
        });
        let result: io::Result<u64> = if item.action == Action::Adopt {
            Ok(track.size)
        } else {
            match &item.decision {
                Decision::Copy => send(storage, &track.path, track.size, &item.dest, &mut |done| {
                    on_progress(Progress::Bytes { index, total, done })
                })
                .map(|()| track.size),
                Decision::Retag(info) => {
                    let work = std::env::temp_dir().join("MusicTakeOut-retag");
                    crate::retag::retagged_copy(track, &work, *info).and_then(|tmp| {
                        let r = std::fs::metadata(&tmp).map(|m| m.len()).and_then(|size| {
                            send(storage, &tmp, size, &item.dest, &mut |done| {
                                on_progress(Progress::Bytes { index, total, done })
                            })
                            .map(|()| size)
                        });
                        let _ = std::fs::remove_file(&tmp);
                        r
                    })
                }
                Decision::Encode(e) => match cache {
                    None => Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        crate::msg!(
                            "変換が必要ですが FFmpeg がありません",
                            "Conversion needed, but FFmpeg isn’t available"
                        ),
                    )),
                    Some(c) => {
                        if !c.is_cached(track, e) {
                            on_progress(Progress::Encoding {
                                index,
                                total,
                                tag: e.tag(),
                            });
                        }
                        match c.get_or_encode(track, e) {
                            Ok((path, fresh)) => {
                                if fresh {
                                    out.encoded += 1;
                                }
                                std::fs::metadata(&path).map(|m| m.len()).and_then(|size| {
                                    send(storage, &path, size, &item.dest, &mut |done| {
                                        on_progress(Progress::Bytes { index, total, done })
                                    })
                                    .map(|()| size)
                                })
                            }
                            Err(err) => Err(err),
                        }
                    }
                },
            }
        };
        match result {
            Ok(sent) => {
                // 取り込んだ曲を同じ場所に入れ直したときは、取り込んだ印を残す。
                let adopted = manifest.get(&item.dest).is_some_and(|e| e.adopted);
                manifest.files.insert(
                    key(&item.dest),
                    ManifestEntry {
                        path: item.dest.join("/"),
                        source: source_rel(track),
                        source_size: track.size,
                        source_mtime: mtime_secs(track),
                        size: sent,
                        variant: item.decision.tag(),
                        adopted,
                    },
                );
                // 前に別の名前で入れていた同じ曲を消す（MTO が入れたものだけ）。
                for old in &item.replaces {
                    let old_path = crate::storage::split_path(old);
                    match storage.remove(&old_path) {
                        Ok(()) => {
                            out.replaced += 1;
                            emptied.push(old_path.clone());
                        }
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                        Err(e) => out.failed.push((
                            old_path.clone(),
                            crate::msg!(
                                "古いファイルを削除できませんでした: {e}",
                                "Couldn’t delete the old file: {e}"
                            ),
                        )),
                    }
                    manifest.files.remove(&old.to_lowercase());
                }
                if item.action == Action::Adopt {
                    out.adopted += 1;
                } else {
                    out.copied += 1;
                    out.bytes += sent;
                }
                since_save += 1;
                if since_save >= SAVE_EVERY {
                    save(manifest)?;
                    since_save = 0;
                }
                on_progress(Progress::Done { index, total });
            }
            Err(e) => {
                on_progress(Progress::Failed {
                    index,
                    total,
                    error: e.to_string(),
                });
                out.failed.push((item.dest.clone(), e.to_string()));
            }
        }
    }
    // 対象から外した曲を消す（MTO が入れたものだけ）。中断したときは消さない。
    if !out.cancelled {
        for e in &plan.remove {
            if cancel() {
                out.cancelled = true;
                break;
            }
            let p = crate::storage::split_path(&e.path);
            match storage.remove(&p) {
                Ok(()) => {
                    out.removed += 1;
                    emptied.push(p.clone());
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => {
                    out.failed.push((
                        p.clone(),
                        crate::msg!("削除できませんでした: {err}", "Couldn’t delete: {err}"),
                    ));
                    continue;
                }
            }
            manifest.files.remove(&e.path.to_lowercase());
        }
    }
    remove_empty_dirs(storage, &plan.music_dir, &emptied);
    save(manifest)?;
    Ok(out)
}

/// 曲を消して空になったフォルダ（アルバム・アーティスト）を消す。音楽フォルダの手前まで遡る。
/// 音楽フォルダの外と、何か残っているフォルダ（ジャケットの画像なども含む）は消さない。消せなくても同期は続ける。
fn remove_empty_dirs(storage: &dyn DeviceStorage, music_dir: &[String], removed: &[Vec<String>]) {
    let mut dirs: std::collections::BTreeSet<Vec<String>> = removed
        .iter()
        .filter_map(|p| p.split_last().map(|(_, dir)| dir.to_vec()))
        .filter(|d| d.len() > music_dir.len() && d.starts_with(music_dir))
        .collect();
    // 深いものから見る。消せたら親も候補にする。
    while let Some(dir) = dirs.iter().max_by_key(|d| d.len()).cloned() {
        dirs.remove(&dir);
        if !matches!(storage.list(&dir), Ok(entries) if entries.is_empty()) {
            continue;
        }
        if storage.remove(&dir).is_err() {
            continue;
        }
        let parent = dir[..dir.len() - 1].to_vec();
        if parent.len() > music_dir.len() {
            dirs.insert(parent);
        }
    }
}

/// 前の同期が途中で切れて残った書きかけのファイル（`.mto-part`）を、同期の対象のフォルダから消す。
/// 消せなくても同期は続ける。
fn remove_partial_files(storage: &dyn DeviceStorage, plan: &Plan) {
    if !storage.leaves_partial_files() {
        return;
    }
    let dirs: std::collections::BTreeSet<&[String]> = plan
        .items
        .iter()
        .filter_map(|i| i.dest.split_last().map(|(_, dir)| dir))
        .collect();
    for dir in dirs {
        let Ok(entries) = storage.list(dir) else {
            continue;
        };
        for e in entries {
            if !e.is_dir && e.name.ends_with(".mto-part") {
                let mut p = dir.to_vec();
                p.push(e.name);
                let _ = storage.remove(&p);
            }
        }
    }
}

fn send(
    storage: &dyn DeviceStorage,
    src: &std::path::Path,
    size: u64,
    dest: &[String],
    tick: &mut dyn FnMut(u64),
) -> io::Result<()> {
    let (_, dir) = dest.split_last().ok_or(io::ErrorKind::InvalidInput)?;
    storage.create_dir_all(dir)?;
    storage.write_from_file_with(dest, src, size, tick)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutTags;
    use crate::storage::memory::MemoryStorage;
    use crate::storage::split_path;
    use std::path::PathBuf;

    fn lib_with(files: &[(&str, &str, &str, u32, &[u8])]) -> (Library, PathBuf) {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("mto-sync-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut tracks = Vec::new();
        for (name, artist, album, tr, data) in files {
            let path = root.join(name);
            std::fs::write(&path, data).unwrap();
            let meta = std::fs::metadata(&path).unwrap();
            tracks.push(Track {
                path: path.clone(),
                rel_path: PathBuf::from(name),
                format: crate::library::AudioFormat::Mp3,
                size: meta.len(),
                modified: meta.modified().ok(),
                tags: LayoutTags {
                    album_artist: Some(artist.to_string()),
                    album: Some(album.to_string()),
                    title: Some(name.trim_end_matches(".mp3").to_string()),
                    track: Some(*tr),
                    ..Default::default()
                },
                duration_ms: 0,
                sample_rate: None,
                bit_depth: None,
                channels: None,
                tag_error: None,
                extra: Default::default(),
                tags_repaired: false,
                key: None,
            });
        }
        (
            Library {
                root: root.clone(),
                tracks,
                errors: vec![],
            },
            root,
        )
    }

    #[test]
    fn copies_then_skips() {
        let (lib, root) = lib_with(&[
            ("a.mp3", "A", "X", 1, b"aaaa"),
            ("b.mp3", "A", "X", 2, b"bb"),
        ]);
        let s = MemoryStorage::new();
        let music = split_path("Music");
        let mut m = Manifest::load(&s).unwrap();

        let p = plan(&lib, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        assert_eq!(p.count(&Action::Copy), 2);
        assert_eq!(p.bytes_to_send(&lib), 6);
        let out = execute(&lib, &s, &mut m, &p, None, |_| {}).unwrap();
        assert_eq!(out.copied, 2);
        assert_eq!(
            s.read_file(&split_path("Music/A/X/01 a.mp3")).unwrap(),
            b"aaaa"
        );

        // 記録を読み直しても、2回目は送らない。
        let m2 = Manifest::load(&s).unwrap();
        let p2 = plan(&lib, &s, &m2, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        assert_eq!(p2.count(&Action::Skip), 2);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn songs_taken_out_of_sync_are_removed_but_missing_ones_kept() {
        let (lib, root) = lib_with(&[
            ("a.mp3", "A", "X", 1, b"aaaa"),
            ("b.mp3", "B", "Y", 1, b"bb"),
            ("c.mp3", "C", "Z", 1, b"c"),
        ]);
        let s = MemoryStorage::new();
        let music = split_path("Music");
        let mut m = Manifest::default();
        let p = plan(&lib, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        execute(&lib, &s, &mut m, &p, None, |_| {}).unwrap();

        // b を対象から外し、c はライブラリから無くなったとする。
        let sub = Library {
            root: lib.root.clone(),
            tracks: vec![lib.tracks[0].clone()],
            errors: vec![],
        };
        let mut p2 = plan(&sub, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        assert_eq!(p2.orphans.len(), 2);
        p2.mark_removals(|src| src == "a.mp3" || src == "b.mp3");
        assert_eq!(p2.remove.len(), 1);
        assert_eq!(p2.orphans.len(), 1);
        assert_eq!(p2.bytes_to_remove(), 2);
        let out = execute(&sub, &s, &mut m, &p2, None, |_| {}).unwrap();
        assert_eq!(out.removed, 1);
        assert!(s.read_file(&split_path("Music/B/Y/01 b.mp3")).is_err());
        assert!(
            s.read_file(&split_path("Music/C/Z/01 c.mp3")).is_ok(),
            "無くなった曲は残す"
        );
        assert!(s.read_file(&split_path("Music/A/X/01 a.mp3")).is_ok());
        assert_eq!(m.files.len(), 2);
        // 空になったアルバムとアーティストのフォルダは消す。音楽フォルダは残す。
        assert!(
            !s.exists(&split_path("Music/B")).unwrap(),
            "空のフォルダは消す"
        );
        assert!(s.exists(&split_path("Music")).unwrap());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn folders_with_other_files_or_albums_are_kept() {
        let (lib, root) = lib_with(&[
            ("a.mp3", "A", "X", 1, b"aaaa"),
            ("b.mp3", "A", "Y", 1, b"bb"),
            ("c.mp3", "C", "Z", 1, b"c"),
        ]);
        let s = MemoryStorage::new();
        let music: Vec<String> = Vec::new();
        let mut m = Manifest::default();
        let p = plan(&lib, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        execute(&lib, &s, &mut m, &p, None, |_| {}).unwrap();
        // C/Z には、手で置いたジャケットの画像がある。
        let jpg = b"jpg";
        s.write_file(&split_path("C/Z/cover.jpg"), &mut &jpg[..], 3)
            .unwrap();

        // a だけ残す（A/Y と C/Z の曲を消す）。
        let sub = Library {
            root: lib.root.clone(),
            tracks: vec![lib.tracks[0].clone()],
            errors: vec![],
        };
        let mut p2 = plan(&sub, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        p2.mark_removals(|_| true);
        let out = execute(&sub, &s, &mut m, &p2, None, |_| {}).unwrap();
        assert_eq!(out.removed, 2);
        assert!(!s.exists(&split_path("A/Y")).unwrap(), "空のアルバムは消す");
        assert!(
            s.exists(&split_path("A/X/01 a.mp3")).unwrap(),
            "ほかのアルバムがあるアーティストは残す"
        );
        assert!(
            s.exists(&split_path("C/Z/cover.jpg")).unwrap(),
            "ほかのファイルがあるフォルダは残す"
        );
        assert!(s.exists(&split_path(".mto/manifest.json")).unwrap());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn never_overwrites_files_mto_did_not_put() {
        let (lib, root) = lib_with(&[("a.mp3", "A", "X", 1, b"new data")]);
        let s = MemoryStorage::new();
        let dest = split_path("Music/A/X/01 a.mp3");
        s.create_dir_all(&dest[..3]).unwrap();
        s.write_bytes(&dest, b"user").unwrap();
        let mut m = Manifest::default();
        let p = plan(
            &lib,
            &s,
            &m,
            &split_path("Music"),
            &LayoutOptions::default(),
            |_| Decision::Copy,
        )
        .unwrap();
        assert_eq!(p.items[0].action, Action::Conflict);
        execute(&lib, &s, &mut m, &p, None, |_| {}).unwrap();
        assert_eq!(
            s.read_file(&dest).unwrap(),
            b"user",
            "手で入れたファイルはそのまま"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn same_size_file_is_adopted() {
        let (lib, root) = lib_with(&[("a.mp3", "A", "X", 1, b"abcd")]);
        let s = MemoryStorage::new();
        let dest = split_path("Music/A/X/01 a.mp3");
        s.create_dir_all(&dest[..3]).unwrap();
        s.write_bytes(&dest, b"abcd").unwrap();
        let mut m = Manifest::default();
        let p = plan(
            &lib,
            &s,
            &m,
            &split_path("Music"),
            &LayoutOptions::default(),
            |_| Decision::Copy,
        )
        .unwrap();
        assert_eq!(p.items[0].action, Action::Adopt);
        let out = execute(&lib, &s, &mut m, &p, None, |_| {}).unwrap();
        assert_eq!((out.copied, out.adopted), (0, 1));
        assert!(m.get(&dest).is_some());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn imported_songs_stay_where_they_are_until_the_source_changes() {
        let (lib, root) = lib_with(&[("a.mp3", "A", "X", 1, b"abcd")]);
        let t = &lib.tracks[0];
        let s = MemoryStorage::new();
        // 手で入れた場所（フォルダーの分け方とは違う）。
        let here = split_path("Hand/Tapes/a.mp3");
        s.create_dir_all(&here[..2]).unwrap();
        s.write_bytes(&here, b"abcd").unwrap();
        let mut m = Manifest::default();
        m.files.insert(
            "hand/tapes/a.mp3".into(),
            ManifestEntry {
                path: "Hand/Tapes/a.mp3".into(),
                source: source_rel(t),
                source_size: t.size,
                source_mtime: mtime_secs(t),
                size: 4,
                variant: Decision::Copy.tag(),
                adopted: true,
            },
        );
        let music = split_path("Music");
        let p = plan(&lib, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        assert_eq!(
            (p.items[0].action.clone(), p.items[0].dest.clone()),
            (Action::Skip, here.clone())
        );
        assert!(p.orphans.is_empty());
        // 送り方が変われば（ここではタグの書き直し）、ふだんどおりフォルダーの分け方の場所に送り直し、取り込んだ場所の曲を置き換える。
        let p = plan(&lib, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Retag(Default::default())
        })
        .unwrap();
        assert_eq!(p.items[0].replaces, vec!["Hand/Tapes/a.mp3".to_string()]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn changed_source_is_updated_and_removed_source_is_kept() {
        let (lib, root) = lib_with(&[("a.mp3", "A", "X", 1, b"v1")]);
        let s = MemoryStorage::new();
        let music = split_path("Music");
        let mut m = Manifest::default();
        let p = plan(&lib, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        execute(&lib, &s, &mut m, &p, None, |_| {}).unwrap();

        // 元の曲を書き換える（大きさが変わる）。
        std::fs::write(&lib.tracks[0].path, b"version 2").unwrap();
        let (lib2, root2) = {
            let mut l = Library {
                root: lib.root.clone(),
                tracks: lib.tracks.clone(),
                errors: vec![],
            };
            let meta = std::fs::metadata(&l.tracks[0].path).unwrap();
            l.tracks[0].size = meta.len();
            l.tracks[0].modified = meta.modified().ok();
            (l, root.clone())
        };
        let p2 = plan(&lib2, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        assert_eq!(p2.items[0].action, Action::Update);
        execute(&lib2, &s, &mut m, &p2, None, |_| {}).unwrap();
        assert_eq!(
            s.read_file(&split_path("Music/A/X/01 a.mp3")).unwrap(),
            b"version 2"
        );

        // ライブラリから消えた曲は、機器から消さずに一覧に出すだけ。
        let empty = Library {
            root: lib.root.clone(),
            tracks: vec![],
            errors: vec![],
        };
        let p3 = plan(&empty, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        assert_eq!(p3.orphans.len(), 1);
        assert!(s.exists(&split_path("Music/A/X/01 a.mp3")).unwrap());
        let _ = std::fs::remove_dir_all(root2);
    }

    #[test]
    fn changing_format_replaces_the_old_file() {
        let (lib, root) = lib_with(&[("a.mp3", "A", "X", 1, b"data")]);
        let s = MemoryStorage::new();
        let music = split_path("Music");
        let mut m = Manifest::default();
        let p = plan(&lib, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        execute(&lib, &s, &mut m, &p, None, |_| {}).unwrap();
        assert!(s.exists(&split_path("Music/A/X/01 a.mp3")).unwrap());

        // 拡張子だけ違う置き場所になったつもりで、並べ方を変える（ここでは曲名を変える）。
        let mut lib2 = Library {
            root: lib.root.clone(),
            tracks: lib.tracks.clone(),
            errors: vec![],
        };
        lib2.tracks[0].tags.title = Some("renamed".into());
        let p2 = plan(&lib2, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        assert_eq!(p2.items[0].action, Action::Update);
        assert_eq!(p2.items[0].replaces, ["Music/A/X/01 a.mp3"]);
        assert!(p2.orphans.is_empty());
        let out = execute(&lib2, &s, &mut m, &p2, None, |_| {}).unwrap();
        assert_eq!(out.replaced, 1);
        assert!(!s.exists(&split_path("Music/A/X/01 a.mp3")).unwrap());
        assert!(s.exists(&split_path("Music/A/X/01 renamed.mp3")).unwrap());
        assert_eq!(m.files.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn removes_partial_files_left_by_an_interrupted_sync() {
        let (lib, root) = lib_with(&[("a.mp3", "A", "X", 1, b"1"), ("b.mp3", "A", "X", 2, b"2")]);
        let s = MemoryStorage::new();
        let music = split_path("Music");
        let mut m = Manifest::default();
        let p = plan(&lib, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        // 前の同期が、別の名前の曲を書いている途中で切れたとする。
        let (_, dir) = p.items[0].dest.split_last().unwrap();
        let mut left = dir.to_vec();
        s.create_dir_all(dir).unwrap();
        left.push("09 gone.mp3.mto-part".into());
        s.write_bytes(&left, b"").unwrap();
        execute(&lib, &s, &mut m, &p, None, |_| {}).unwrap();
        assert!(!s.exists(&left).unwrap());
        assert_eq!(s.list(dir).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn reports_bytes_written_up_to_each_file_size() {
        let (lib, root) = lib_with(&[
            ("a.mp3", "A", "X", 1, b"12345"),
            ("b.mp3", "A", "X", 2, b"123"),
        ]);
        let s = MemoryStorage::new();
        let mut m = Manifest::default();
        let p = plan(
            &lib,
            &s,
            &m,
            &split_path("Music"),
            &LayoutOptions::default(),
            |_| Decision::Copy,
        )
        .unwrap();
        let mut last: Vec<(usize, u64)> = Vec::new();
        execute(&lib, &s, &mut m, &p, None, |e| {
            if let Progress::Bytes { index, done, .. } = e {
                match last.last_mut() {
                    Some((i, d)) if *i == index => {
                        assert!(done >= *d);
                        *d = done;
                    }
                    _ => last.push((index, done)),
                }
            }
        })
        .unwrap();
        let mut sizes: Vec<u64> = last.iter().map(|(_, d)| *d).collect();
        sizes.sort();
        assert_eq!(sizes, [3, 5]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn cancel_stops_before_the_next_song_and_keeps_what_was_sent() {
        let (lib, root) = lib_with(&[
            ("a.mp3", "A", "X", 1, b"1"),
            ("b.mp3", "A", "X", 2, b"2"),
            ("c.mp3", "A", "X", 3, b"3"),
        ]);
        let s = MemoryStorage::new();
        let music = split_path("Music");
        let mut m = Manifest::default();
        let p = plan(&lib, &s, &m, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        let sent = std::cell::Cell::new(0);
        let out = execute_cancellable(&lib, &s, &mut m, &p, None, &|| sent.get() >= 1, |e| {
            if let Progress::Done { .. } = e {
                sent.set(sent.get() + 1);
            }
        })
        .unwrap();
        assert!(out.cancelled);
        assert_eq!(out.copied, 1);
        // 送り終えた1曲は記録に残り、次の計画では「入っている」になる。
        let m2 = Manifest::load(&s).unwrap();
        let p2 = plan(&lib, &s, &m2, &music, &LayoutOptions::default(), |_| {
            Decision::Copy
        })
        .unwrap();
        assert_eq!((p2.count(&Action::Skip), p2.count(&Action::Copy)), (1, 2));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn colliding_destinations_get_numbered() {
        let (lib, root) = lib_with(&[("a.mp3", "A", "X", 1, b"1"), ("b.mp3", "A", "X", 1, b"2")]);
        let mut lib = lib;
        lib.tracks[1].tags.title = Some("a".into());
        let s = MemoryStorage::new();
        let p = plan(
            &lib,
            &s,
            &Manifest::default(),
            &[],
            &LayoutOptions::default(),
            |_| Decision::Copy,
        )
        .unwrap();
        let dests: Vec<_> = p.items.iter().map(|i| i.dest.join("/")).collect();
        assert_eq!(dests, ["A/X/01 a.mp3", "A/X/01 a (2).mp3"]);
        let _ = std::fs::remove_dir_all(root);
    }
}
