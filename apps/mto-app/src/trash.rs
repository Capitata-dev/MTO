//! 曲・アルバムを削除する（Windows のごみ箱へ移す。ごみ箱から元に戻せる）。

use crate::{AppState, Res, blocking, ensure_library, err};
use mto_core::library::AudioFormat;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::State;

/// 選んだアルバム（またはそれぞれの曲）のファイルをごみ箱へ移し、ライブラリを読み直す。
/// アルバムのフォルダーに曲がひとつも残らなければ、ジャケットなどごと、フォルダーもごみ箱へ移す。
#[tauri::command]
pub async fn delete_songs(
    state: State<'_, AppState>,
    player: State<'_, crate::player::PlayerState>,
    albums: Vec<String>,
    ids: Vec<String>,
) -> Res<usize> {
    if state.syncing.load(Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "同期の完了後に削除してください",
            "Wait for the sync to finish"
        ));
    }
    let (lib, infos) = ensure_library(&state, false).await?;
    let mut idx: Vec<usize> = Vec::new();
    for key in &albums {
        if let Some(a) = infos.iter().find(|a| &a.key == key) {
            idx.extend(a.track_indexes.iter().copied());
        }
    }
    let want: HashSet<&str> = ids.iter().map(String::as_str).collect();
    idx.extend(
        lib.tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| want.contains(crate::rel_key(t).as_str()))
            .map(|(i, _)| i),
    );
    idx.sort_unstable();
    idx.dedup();
    if idx.is_empty() {
        return Ok(0);
    }
    let gone: HashSet<String> = idx
        .iter()
        .map(|&i| crate::rel_key(&lib.tracks[i]))
        .collect();
    // 鳴らしている曲は、ファイルを開いたままなので先に止める。
    crate::player::release(&player, &gone);
    let files: Vec<PathBuf> = idx.iter().map(|&i| lib.tracks[i].path.clone()).collect();
    let root = lib.root.clone();
    let n = files.len();
    blocking(move || {
        let mut dirs: Vec<PathBuf> = files
            .iter()
            .filter_map(|f| f.parent().map(Path::to_path_buf))
            .collect();
        dirs.sort();
        dirs.dedup();
        patiently(&files)?;
        // 曲が残っていないアルバムのフォルダーは、残りのファイル（ジャケットなど）ごと移す。
        let empty: Vec<PathBuf> = dirs
            .into_iter()
            .filter(|d| d != &root && d.starts_with(&root) && no_songs_left(d))
            .collect();
        patiently(&empty)
    })
    .await?;
    ensure_library(&state, true).await?;
    Ok(n)
}

/// 止めたばかりの再生がまだファイルを開いていることがあるので、まだ残っているものを少し待ってから移し直す（3 秒まで）。
fn patiently(paths: &[PathBuf]) -> Res<()> {
    for i in 0.. {
        let left: Vec<PathBuf> = paths.iter().filter(|p| p.exists()).cloned().collect();
        if left.is_empty() {
            return Ok(());
        }
        match to_trash(&left) {
            Err(_) if i < 20 => std::thread::sleep(std::time::Duration::from_millis(150)),
            r => return r,
        }
    }
    Ok(())
}

/// フォルダーの中（下の階層も）に曲がもうないか。読めなければ「ある」とみなして残す。
fn no_songs_left(dir: &Path) -> bool {
    fn walk(d: &Path, depth: usize) -> Option<bool> {
        for e in std::fs::read_dir(d).ok()? {
            let p = e.ok()?.path();
            if p.is_dir() {
                if depth == 0 || !walk(&p, depth - 1)? {
                    return Some(false);
                }
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .and_then(AudioFormat::from_extension)
                .is_some()
            {
                return Some(false);
            }
        }
        Some(true)
    }
    dir.is_dir() && walk(dir, 3).unwrap_or(false)
}

/// ごみ箱へ移す。試験（tools/e2e）のときは、ふだんのごみ箱を汚さないよう、試験の機器のフォルダーの隣の `trash` へ移す。
fn to_trash(paths: &[PathBuf]) -> Res<()> {
    if let Some(root) = mto_device::targets::test_root() {
        let bin = root.parent().unwrap_or(&root).join("trash");
        std::fs::create_dir_all(&bin).map_err(err)?;
        for (i, p) in paths.iter().enumerate() {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            std::fs::rename(p, bin.join(format!("{}-{i}-{name}", std::process::id())))
                .map_err(err)?;
        }
        return Ok(());
    }
    windows_trash(paths)
}

#[cfg(windows)]
fn windows_trash(paths: &[PathBuf]) -> Res<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW,
        SHFileOperationW,
    };
    use windows::core::PCWSTR;
    // パスを NUL で区切り、最後を NUL 2 つで終える。
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        from.extend(p.as_os_str().encode_wide());
        from.push(0);
    }
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_NOERRORUI.0 | FOF_SILENT.0) as u16,
        ..Default::default()
    };
    // SAFETY: `from` は呼んでいるあいだ生きていて、決まりどおり NUL 2 つで終わっている。
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.fAnyOperationsAborted.as_bool() {
        return Err(mto_core::msg!(
            "ごみ箱へ移せないファイルがありました",
            "Some files couldn't be moved to the Recycle Bin"
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn windows_trash(_paths: &[PathBuf]) -> Res<()> {
    Err(mto_core::msg!(
        "この OS ではまだ削除できません",
        "Not supported on this OS"
    ))
}
