//! CD の取り込み。目次を読み、MusicBrainz で曲名を調べ、FLAC にしてライブラリに書く。
//!
//! 調べた結果は盤（Disc ID）ごとに覚えておき、同じ盤なら調べ直さない（画面は数秒ごとに様子を見に来る）。

use crate::{AppState, Res, base64, blocking, err};
use mto_core::discid::Toc;
use mto_core::library::{self, Library};
use mto_core::musicbrainz::{self, CdRelease};
use mto_core::rip::{self, RipFormat, RipMeta, Unreadable};
use mto_device::cdrom::{self, CdReader};
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// 調べた盤。
struct Looked {
    disc_id: String,
    releases: Vec<CdRelease>,
    lookup_error: Option<String>,
    /// MusicBrainz で調べたか（設定で調べないときは false）。
    looked_up: bool,
    /// 照合に使った CDDB サーバーの URL。設定が変わったら調べ直す。
    cddb_url: Option<String>,
    at: Instant,
}

/// つながらなかったときは、この間をおいて調べ直す。
const RETRY_AFTER: Duration = Duration::from_secs(30);

impl Looked {
    fn reusable(&self, disc_id: &str, lookup: bool, cddb_url: Option<&str>) -> bool {
        self.disc_id == disc_id
            && self.looked_up == lookup
            && self.cddb_url.as_deref() == cddb_url
            && (self.lookup_error.is_none() || self.at.elapsed() < RETRY_AFTER)
    }
}

#[derive(Default)]
pub struct CdState {
    last: Arc<Mutex<Option<Arc<Looked>>>>,
    /// 調べるのは一度に1つ。ホームと CD の画面が同時に聞きに来ても、MusicBrainz には1回だけ問い合わせる。
    looking: Arc<Mutex<()>>,
    /// 取り込み中は true。同時に2つ走らせない。
    ripping: AtomicBool,
    cancel: Arc<AtomicBool>,
}

#[derive(Serialize)]
pub struct DriveView {
    drive: String,
    name: String,
}

/// CD ドライブの一覧（盤が入っていなくても出す）。
#[tauri::command]
pub async fn cd_drives() -> Res<Vec<DriveView>> {
    blocking(|| {
        Ok(cdrom::list_drives()
            .into_iter()
            .map(|d| DriveView {
                drive: d.drive,
                name: d.name,
            })
            .collect())
    })
    .await
}

#[derive(Serialize)]
pub struct TrackView {
    number: u8,
    seconds: f64,
}

#[derive(Serialize)]
pub struct ReleaseTrackView {
    number: u32,
    title: String,
    artist: String,
}

#[derive(Serialize)]
pub struct ReleaseView {
    release_id: String,
    title: String,
    artist: String,
    date: Option<String>,
    country: Option<String>,
    exact: bool,
    disc_number: u32,
    disc_total: u32,
    tracks: Vec<ReleaseTrackView>,
    /// 取り込み先のフォルダ（ライブラリの中）。
    folder: String,
    /// もうライブラリにある曲の番号。
    existing: Vec<u8>,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum DiscView {
    /// 盤が入っていない。
    NoDisc,
    /// 音楽の入っていない盤。
    NoAudio,
    Ready {
        drive: String,
        product: Option<String>,
        disc_id: String,
        tracks: Vec<TrackView>,
        total_seconds: f64,
        /// 候補。Disc ID が一致したものが先。
        releases: Vec<ReleaseView>,
        /// 候補がないときの取り込み先と、もうある曲。
        unknown_folder: String,
        unknown_existing: Vec<u8>,
        /// MusicBrainz につながらなかった。
        lookup_error: Option<String>,
    },
}

/// 読み込み済みのライブラリ（まだなら `None`）。
fn loaded_library(state: &AppState) -> Option<Arc<Library>> {
    state
        .library
        .lock()
        .unwrap()
        .as_ref()
        .map(|l| l.lib.clone())
}

/// 曲の情報。複数枚組の別の盤がもうライブラリにあれば、アルバムアーティストをその盤に合わせる。
fn meta_for(
    r: Option<&CdRelease>,
    disc_id: &str,
    number: u8,
    count: usize,
    known: Option<&Library>,
) -> RipMeta {
    match r {
        Some(r) => {
            let mut m = RipMeta::from_release(r, number as u32);
            if let Some(aa) = known.and_then(|l| {
                library::sibling_album_artist(&l.tracks, &m.album, m.disc, m.disc_total)
            }) && aa != m.album_artist
            {
                m.album_artist = aa;
                m.album_artist_sort = None;
            }
            m
        }
        None => RipMeta::unknown(disc_id, number as u32, count as u32),
    }
}

fn folder_and_existing(
    r: Option<&CdRelease>,
    toc: &Toc,
    disc_id: &str,
    library: Option<&Path>,
    format: RipFormat,
    known: Option<&Library>,
) -> (String, Vec<u8>) {
    let Some(lib) = library else {
        return (String::new(), Vec::new());
    };
    let count = toc.track_count();
    let numbers = toc.first_track..=toc.last_track;
    let folder = meta_for(r, disc_id, toc.first_track, count, known)
        .library_path_as(lib, format)
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let existing = numbers
        .filter(|&n| {
            meta_for(r, disc_id, n, count, known)
                .library_path_as(lib, format)
                .exists()
        })
        .collect();
    (folder, existing)
}

/// 入っている盤の様子。盤が変わったときだけ MusicBrainz で調べる。
#[tauri::command]
pub async fn cd_info(
    state: State<'_, AppState>,
    cd: State<'_, CdState>,
    drive: String,
) -> Res<DiscView> {
    if cd.ripping.load(Ordering::SeqCst) {
        return Err(mto_core::msg!("取り込み中です", "Import in progress"));
    }
    let settings = state.snapshot();
    let library = settings.cd.dir.clone().or(settings.library.clone());
    let lookup = settings.cd.lookup;
    let cddb_url = settings
        .cd
        .cddb_url
        .as_deref()
        .and_then(|u| mto_core::cddb::normalize_url(u).ok().flatten());
    let format = settings.cd.format;
    let known = loaded_library(&state);
    let last = cd.last.clone();
    let looking = cd.looking.clone();
    let view = blocking(move || {
        let reader = CdReader::open(&drive).map_err(err)?;
        let toc = match reader.read_toc() {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::Unsupported => {
                return Ok(DiscView::NoAudio);
            }
            Err(_) => return Ok(DiscView::NoDisc),
        };
        let disc_id = toc.musicbrainz_id();
        let cached = || {
            last.lock()
                .unwrap()
                .clone()
                .filter(|l| l.reusable(&disc_id, lookup, cddb_url.as_deref()))
        };
        let looked = match cached() {
            Some(l) => l,
            None if !lookup && cddb_url.is_none() => Arc::new(Looked {
                disc_id: disc_id.clone(),
                releases: Vec::new(),
                lookup_error: None,
                looked_up: false,
                cddb_url: None,
                at: Instant::now(),
            }),
            None => {
                // ほかの呼び出しが調べている間は待ち、その結果を使う。
                let _turn = looking.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(l) = cached() {
                    l
                } else {
                    let (mut releases, mut lookup_error) = if lookup {
                        match musicbrainz::lookup(&toc) {
                            Ok(r) => (r, None),
                            Err(e) => (Vec::new(), Some(e.to_string())),
                        }
                    } else {
                        (Vec::new(), None)
                    };
                    // 作曲者などは候補ごとにもう1回問い合わせる（間隔は musicbrainz が守る）。
                    // 取れなくても取り込みはできるので、失敗は無視する。
                    for r in releases.iter_mut().take(4) {
                        let _ = musicbrainz::add_details(r);
                    }
                    // MusicBrainz に完全一致する盤がないときだけ、設定された CDDB サーバーにも照合する。
                    if !releases.iter().any(|r| r.exact)
                        && let Some(url) = cddb_url.as_deref()
                    {
                        match mto_core::cddb::lookup(&toc, url) {
                            Ok(extra) => {
                                if !extra.is_empty() {
                                    releases.extend(extra);
                                    releases.sort_by_key(|r| !r.exact);
                                    lookup_error = None;
                                }
                            }
                            Err(e) => {
                                // 長さの近い盤が MusicBrainz にあっても伝える（時間をおいて照合し直すため）。
                                if lookup_error.is_none() {
                                    lookup_error = Some(e.to_string());
                                }
                            }
                        }
                    }
                    let l = Arc::new(Looked {
                        disc_id: disc_id.clone(),
                        releases,
                        lookup_error,
                        looked_up: lookup,
                        cddb_url: cddb_url.clone(),
                        at: Instant::now(),
                    });
                    *last.lock().unwrap() = Some(l.clone());
                    l
                }
            }
        };
        let lib = library.as_deref().map(Path::new);
        let releases = looked
            .releases
            .iter()
            .map(|r| {
                let (folder, existing) =
                    folder_and_existing(Some(r), &toc, &disc_id, lib, format, known.as_deref());
                ReleaseView {
                    release_id: r.release_id.clone(),
                    title: r.title.clone(),
                    artist: r.artist.clone(),
                    date: r.date.clone(),
                    country: r.country.clone(),
                    exact: r.exact,
                    disc_number: r.disc_number,
                    disc_total: r.disc_total,
                    tracks: r
                        .tracks
                        .iter()
                        .map(|t| ReleaseTrackView {
                            number: t.number,
                            title: t.title.clone(),
                            artist: t.artist.clone(),
                        })
                        .collect(),
                    folder,
                    existing,
                }
            })
            .collect();
        let (unknown_folder, unknown_existing) =
            folder_and_existing(None, &toc, &disc_id, lib, format, None);
        let view = DiscView::Ready {
            product: reader.product_name(),
            drive,
            tracks: (toc.first_track..=toc.last_track)
                .map(|n| TrackView {
                    number: n,
                    seconds: toc.track_seconds(n).unwrap_or(0.0),
                })
                .collect(),
            total_seconds: toc.total_seconds(),
            disc_id,
            releases,
            unknown_folder,
            unknown_existing,
            lookup_error: looked.lookup_error.clone(),
        };
        Ok(view)
    })
    .await?;
    Ok(view)
}

/// 見つからなかった CD を、名前で MusicBrainz から探す（「検索…」）。
/// 曲数が合う盤を候補に足し、足した候補の ID を返す。
#[tauri::command]
pub async fn cd_search(
    state: State<'_, AppState>,
    cd: State<'_, CdState>,
    drive: String,
    query: String,
) -> Res<Vec<String>> {
    let settings = state.snapshot();
    let lookup = settings.cd.lookup;
    let cddb_url = settings
        .cd
        .cddb_url
        .as_deref()
        .and_then(|u| mto_core::cddb::normalize_url(u).ok().flatten());
    let looked = cd.last.lock().unwrap().clone();
    let found = blocking(move || {
        let reader = CdReader::open(&drive).map_err(err)?;
        let toc = reader.read_toc().map_err(err)?;
        let disc_id = toc.musicbrainz_id();
        let n = toc.track_count();
        let hits = musicbrainz::search_albums(&query, None, None, 0).map_err(err)?;
        let mut out = Vec::new();
        for h in hits.iter().filter(|h| h.track_count as usize >= n).take(4) {
            if let Ok(Some(mut r)) = musicbrainz::release_for_disc(&h.release_id, &disc_id, n) {
                let _ = musicbrainz::add_details(&mut r);
                out.push(r);
            }
        }
        Ok((disc_id, out))
    })
    .await?;
    let (disc_id, found) = found;
    let ids: Vec<String> = found.iter().map(|r| r.release_id.clone()).collect();
    let mut releases: Vec<CdRelease> = looked
        .filter(|l| l.disc_id == disc_id)
        .map(|l| l.releases.clone())
        .unwrap_or_default();
    // 探したものを先に（もとの候補は後ろに残す）。
    releases.retain(|r| !ids.contains(&r.release_id));
    let mut all = found;
    all.extend(releases);
    *cd.last.lock().unwrap() = Some(Arc::new(Looked {
        disc_id,
        releases: all,
        lookup_error: None,
        looked_up: lookup,
        cddb_url,
        at: Instant::now(),
    }));
    Ok(ids)
}

/// 盤のジャケット（data URL）。なければ None。
#[tauri::command]
pub async fn cd_cover(state: State<'_, AppState>, release_id: String) -> Res<Option<String>> {
    if !state.snapshot().cd.covers {
        return Ok(None);
    }
    blocking(move || {
        Ok(musicbrainz::front_cover(&release_id).map(|b| {
            let mime = if b.starts_with(b"\x89PNG") {
                "image/png"
            } else {
                "image/jpeg"
            };
            format!("data:{mime};base64,{}", base64(&b))
        }))
    })
    .await
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum RipEvent {
    /// この曲を読み始めた。
    Track { number: u8 },
    /// 読んだ割合（0〜1）。
    Progress { number: u8, ratio: f64 },
    /// 書き終えた（`existed` はもうあったので読まなかった）。
    Done { number: u8, existed: bool },
}

#[derive(Serialize)]
pub struct Unread {
    track: u8,
    seconds: f64,
}

#[derive(Serialize)]
pub struct RipOutcome {
    done: Vec<u8>,
    cancelled: bool,
    /// 読めない所があって止めた。
    unreadable: Option<Unread>,
}

/// トレーが開いているか。ドライブが答えなければ None。
#[tauri::command(async)]
pub fn cd_tray(drive: String) -> Option<bool> {
    CdReader::tray_open(&drive)
}

/// トレーを開く・閉じる。開いた後の様子（開いていれば true）を返す。取り込み中はできない。
#[tauri::command(async)]
pub fn cd_toggle_tray(cd: State<'_, CdState>, drive: String) -> Res<bool> {
    if cd.ripping.load(Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "取り込み中はトレーを開けません",
            "Can’t open the tray while importing"
        ));
    }
    let open = CdReader::tray_open(&drive).unwrap_or(false);
    let reader = CdReader::open(&drive).map_err(err)?;
    if open {
        reader.load().map_err(err)?;
    } else {
        reader.eject().map_err(err)?;
    }
    Ok(!open)
}

#[tauri::command(async)]
pub fn cd_cancel(cd: State<'_, CdState>) {
    cd.cancel.store(true, Ordering::SeqCst);
}

/// 取り込み中か。
pub fn is_ripping(cd: &CdState) -> bool {
    cd.ripping.load(Ordering::SeqCst)
}

/// 取り込み中なら止めて、書きかけのファイルを片付け終えるまで待つ（アプリを終える前に）。
pub fn stop_ripping(cd: &CdState) {
    if !cd.ripping.load(Ordering::SeqCst) {
        return;
    }
    cd.cancel.store(true, Ordering::SeqCst);
    for _ in 0..100 {
        if !cd.ripping.load(Ordering::SeqCst) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// 選んだ曲を取り込む。`release_id` がなければ曲名の分からない盤として取り込む。
/// 読めない所があれば、無音で埋めずにその曲で止める。
#[tauri::command]
pub async fn cd_rip(
    app: AppHandle,
    state: State<'_, AppState>,
    cd: State<'_, CdState>,
    drive: String,
    release_id: Option<String>,
    tracks: Vec<u8>,
    again: Option<bool>,
) -> Res<RipOutcome> {
    // もう一度取り込むときは、もうある曲も書き直す。
    let again = again.unwrap_or(false);
    let settings = state.snapshot();
    let library = settings
        .cd
        .dir
        .clone()
        .or(settings.library.clone())
        .ok_or(mto_core::msg!(
            "ライブラリのフォルダーを選択してください",
            "Choose a library folder"
        ))?;
    let format = settings.cd.format;
    let covers = settings.cd.covers;
    let known = loaded_library(&state);
    if cd.ripping.swap(true, Ordering::SeqCst) {
        return Err(mto_core::msg!("取り込み中です", "Import in progress"));
    }
    cd.cancel.store(false, Ordering::SeqCst);
    let looked = cd.last.lock().unwrap().clone();
    let cancel = cd.cancel.clone();
    let own = state.own_files.clone();
    let result = blocking(move || {
        let mut reader = CdReader::open(&drive).map_err(err)?;
        let toc = reader.read_toc().map_err(err)?;
        let disc_id = toc.musicbrainz_id();
        let release = looked
            .as_ref()
            .filter(|l| l.disc_id == disc_id)
            .and_then(|l| {
                release_id
                    .as_ref()
                    .and_then(|id| l.releases.iter().find(|r| &r.release_id == id))
            })
            .cloned();
        let cover = release
            .as_ref()
            .filter(|_| covers)
            .and_then(|r| musicbrainz::front_cover(&r.release_id));
        let lib = Path::new(&library);
        let mut out = RipOutcome {
            done: Vec::new(),
            cancelled: false,
            unreadable: None,
        };
        for n in tracks {
            if cancel.load(Ordering::SeqCst) {
                out.cancelled = true;
                break;
            }
            let meta = meta_for(
                release.as_ref(),
                &disc_id,
                n,
                toc.track_count(),
                known.as_deref(),
            );
            let target = meta.library_path_as(lib, format);
            if !again && target.exists() {
                let _ = app.emit(
                    "rip",
                    RipEvent::Done {
                        number: n,
                        existed: true,
                    },
                );
                out.done.push(n);
                continue;
            }
            let _ = app.emit("rip", RipEvent::Track { number: n });
            let mut last = std::time::Instant::now();
            let path = rip::rip_track(
                &mut reader,
                &toc,
                n,
                &target,
                &|| cancel.load(Ordering::SeqCst),
                &mut |done, total| {
                    if last.elapsed() >= std::time::Duration::from_millis(200) {
                        last = std::time::Instant::now();
                        let ratio = done as f64 / total.max(1) as f64;
                        let _ = app.emit("rip", RipEvent::Progress { number: n, ratio });
                    }
                },
            );
            match path {
                Ok(path) => {
                    rip::write_tags(&path, &meta, cover.as_deref()).map_err(err)?;
                    // 曲名の分かった CD は、増えた曲の確認に出さない。
                    if release.is_some() {
                        own.lock().unwrap().insert(path.clone());
                    }
                    let _ = app.emit(
                        "rip",
                        RipEvent::Done {
                            number: n,
                            existed: false,
                        },
                    );
                    out.done.push(n);
                }
                Err(_) if cancel.load(Ordering::SeqCst) => {
                    out.cancelled = true;
                    break;
                }
                Err(e) => match Unreadable::of(&e) {
                    Some(u) => {
                        out.unreadable = Some(Unread {
                            track: u.track,
                            seconds: u.seconds,
                        });
                        break;
                    }
                    None => return Err(err(e)),
                },
            }
        }
        Ok(out)
    })
    .await;
    cd.ripping.store(false, Ordering::SeqCst);
    result
}
