//! エクスプローラーからドロップした曲・フォルダーを、ライブラリにコピーする。

use crate::{AppState, Res, blocking, ensure_library, err};
use mto_core::layout::sanitize_component;
use mto_core::library::{self, AudioFormat};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::State;

/// コピーした結果。
#[derive(Serialize)]
pub struct DropResult {
    /// コピーした曲の数。
    added: usize,
    /// もうライブラリにあった曲の数（ライブラリの中から落とした曲、同じ名前で大きさも同じ曲）。
    already: usize,
}

/// フォルダーはそのままの形で、ライブラリの直下にコピーする（曲とジャケットの画像だけ）。
/// 曲のファイルは、タグのアーティストとアルバムのフォルダーを作ってコピーする。ほかのファイルは無視する。
#[tauri::command]
pub async fn import_dropped(state: State<'_, AppState>, paths: Vec<String>) -> Res<DropResult> {
    if state.syncing.load(Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "同期の完了後に追加してください",
            "Wait for the sync to finish"
        ));
    }
    let Some(root) = state.snapshot().library.map(PathBuf::from) else {
        return Err(mto_core::msg!(
            "先にライブラリのフォルダーを選んでください",
            "Choose a library folder first"
        ));
    };
    let r = blocking(move || {
        let mut res = DropResult {
            added: 0,
            already: 0,
        };
        for p in paths.iter().map(PathBuf::from) {
            if p.starts_with(&root) {
                res.already += count_songs(&p);
                continue;
            }
            if p.is_dir() {
                let base = p
                    .file_name()
                    .map(|n| sanitize_component(&n.to_string_lossy()))
                    .unwrap_or_default();
                let mut files = Vec::new();
                collect(&p, 8, &mut files);
                for f in files {
                    let rel = f.strip_prefix(&p).unwrap_or(&f);
                    let rel = std::iter::once(base.clone())
                        .chain(
                            rel.components()
                                .map(|c| c.as_os_str().to_string_lossy().into_owned()),
                        )
                        .collect::<Vec<_>>()
                        .join("/");
                    copy_one(&root, &f, &rel, &mut res)?;
                }
            } else if is_song(&p) {
                let rel = place_of(&p);
                copy_one(&root, &p, &rel, &mut res)?;
            }
        }
        Ok(res)
    })
    .await?;
    if r.added > 0 {
        ensure_library(&state, true).await?;
    }
    Ok(r)
}

fn is_song(p: &Path) -> bool {
    p.extension()
        .and_then(|x| x.to_str())
        .and_then(AudioFormat::from_extension)
        .is_some()
}

fn is_picture(p: &Path) -> bool {
    p.extension().and_then(|x| x.to_str()).is_some_and(|x| {
        ["jpg", "jpeg", "png"]
            .iter()
            .any(|e| x.eq_ignore_ascii_case(e))
    })
}

/// 曲と画像を集める（隠しフォルダーは見ない）。
fn collect(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() {
            if depth > 0 {
                collect(&p, depth - 1, out);
            }
        } else if is_song(&p) || is_picture(&p) {
            out.push(p);
        }
    }
}

fn count_songs(p: &Path) -> usize {
    if p.is_dir() {
        let mut v = Vec::new();
        collect(p, 8, &mut v);
        v.iter().filter(|f| is_song(f)).count()
    } else {
        usize::from(is_song(p))
    }
}

/// 1 曲だけ落としたときの置き場所：「アルバムアーティスト/アルバム/ファイル名」。
fn place_of(p: &Path) -> String {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let t = library::read_one(p);
    let tag = |f: fn(&library::Track) -> Option<&String>| {
        t.as_ref()
            .and_then(f)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(sanitize_component)
    };
    let artist = tag(|t| t.tags.album_artist.as_ref())
        .or_else(|| tag(|t| t.tags.artist.as_ref()))
        .unwrap_or_else(|| "Unknown Artist".into());
    let album = tag(|t| t.tags.album.as_ref()).unwrap_or_else(|| "Unknown Album".into());
    format!("{artist}/{album}/{name}")
}

fn copy_one(root: &Path, from: &Path, rel: &str, res: &mut DropResult) -> Res<()> {
    let size = std::fs::metadata(from).map_err(err)?.len();
    let (rel, same) = crate::device_import::free_place(root, rel, size);
    let song = is_song(from);
    if same {
        res.already += usize::from(song);
        return Ok(());
    }
    let to = root.join(&rel);
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).map_err(err)?;
    }
    // 書きかけを残さないよう、別名で書いてから名前を変える。
    let tmp = to.with_extension("mto-part");
    std::fs::copy(from, &tmp).map_err(err)?;
    std::fs::rename(&tmp, &to).map_err(err)?;
    res.added += usize::from(song);
    Ok(())
}
