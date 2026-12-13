//! プロパティのダイアログと、エクスプローラーで表示。

use crate::{AppState, Res, blocking, ensure_library, err, format_text, rel_key};
use mto_core::library::{self, Library};
use mto_core::props;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;
use tauri::State;

/// 開いた曲（1曲かアルバム全体か、選んだ曲）のプロパティ。
#[derive(Serialize)]
pub struct PropsView {
    /// 全部の曲で同じ値。
    values: BTreeMap<String, String>,
    /// 曲ごとに違う項目（「（複数の値）」と出す）。
    mixed: Vec<String>,
    /// 曲の数。
    count: usize,
    /// 書き換えられるか（WAV・AIFF が1曲でも入っていれば false）。
    editable: bool,
    /// 1曲のときだけ。
    file: Option<FileView>,
    /// ジャケットを引くアルバムの鍵（1つのアルバムにまとまるときだけ）。
    album_key: Option<String>,
}

#[derive(Serialize)]
pub struct FileView {
    path: String,
    format: String,
    channels: Option<u8>,
    bitrate_kbps: Option<u64>,
    duration_ms: u64,
    size: u64,
    modified: Option<u64>,
}

/// アルバムの鍵か、曲の id（ライブラリからの相対パス）の一覧から、曲を引く。
fn pick<'a>(
    lib: &'a Library,
    albums: &[library::AlbumInfo],
    album: &Option<String>,
    ids: &[String],
) -> Res<Vec<&'a library::Track>> {
    let ts: Vec<&library::Track> = match album {
        Some(key) => albums
            .iter()
            .find(|a| &a.key == key)
            .ok_or(mto_core::msg!(
                "アルバムが見つかりません",
                "Album not found"
            ))?
            .track_indexes
            .iter()
            .map(|&i| &lib.tracks[i])
            .collect(),
        None => lib
            .tracks
            .iter()
            .filter(|t| ids.contains(&rel_key(t)))
            .collect(),
    };
    if ts.is_empty() {
        return Err(mto_core::msg!("曲が見つかりません", "Song not found"));
    }
    Ok(ts)
}

#[tauri::command]
pub async fn props_read(
    state: State<'_, AppState>,
    album: Option<String>,
    ids: Vec<String>,
) -> Res<PropsView> {
    let (lib, albums) = ensure_library(&state, false).await?;
    blocking(move || {
        let ts = pick(&lib, &albums, &album, &ids)?;
        let each: Vec<BTreeMap<String, String>> = ts.iter().map(|t| props::read(t)).collect();
        let mut values = BTreeMap::new();
        let mut mixed = Vec::new();
        for (name, _) in props::FIELDS {
            let first = each[0].get(*name);
            if each.iter().all(|m| m.get(*name) == first) {
                if let Some(v) = first {
                    values.insert(name.to_string(), v.clone());
                }
            } else {
                mixed.push(name.to_string());
            }
        }
        let file = (ts.len() == 1).then(|| {
            let t = ts[0];
            FileView {
                path: t.path.to_string_lossy().into_owned(),
                format: format_text(t),
                channels: t.channels,
                bitrate_kbps: (t.duration_ms > 0).then(|| t.size * 8 / t.duration_ms),
                duration_ms: t.duration_ms,
                size: t.size,
                modified: t
                    .modified
                    .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs()),
            }
        });
        let album_key = album.clone().or_else(|| {
            let owner = |t: &library::Track| {
                albums
                    .iter()
                    .find(|a| {
                        a.track_indexes
                            .iter()
                            .any(|&i| std::ptr::eq(&lib.tracks[i], t))
                    })
                    .map(|a| a.key.clone())
            };
            let first = owner(ts[0])?;
            ts.iter()
                .all(|t| owner(t).as_deref() == Some(&first))
                .then_some(first)
        });
        Ok(PropsView {
            values,
            mixed,
            count: ts.len(),
            editable: ts.iter().all(|t| props::editable(t.format)),
            file,
            album_key,
        })
    })
    .await
}

/// 変えた項目を全部の曲に書く。終わったらライブラリを読み直す（画面側で）。
#[tauri::command]
pub async fn props_save(
    state: State<'_, AppState>,
    album: Option<String>,
    ids: Vec<String>,
    changes: BTreeMap<String, String>,
) -> Res<()> {
    if state.syncing.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(mto_core::msg!(
            "同期中はタグを書き換えられません",
            "Can’t edit tags while syncing"
        ));
    }
    let (lib, albums): (Arc<Library>, _) = ensure_library(&state, false).await?;
    blocking(move || {
        let ts = pick(&lib, &albums, &album, &ids)?;
        if !ts.iter().all(|t| props::editable(t.format)) {
            return Err(mto_core::msg!(
                "WAV と AIFF のタグは書き換えられません",
                "WAV and AIFF tags can’t be changed"
            ));
        }
        for t in ts {
            props::write(&t.path, &changes).map_err(|e| format!("{}: {e}", t.path.display()))?;
        }
        Ok(())
    })
    .await
}

/// エクスプローラーで表示する。アルバムは最初の曲のフォルダーを、曲はそのファイルを選んで開く。
#[tauri::command]
pub async fn reveal(
    state: State<'_, AppState>,
    album: Option<String>,
    ids: Vec<String>,
) -> Res<()> {
    let (lib, albums) = ensure_library(&state, false).await?;
    let ts = pick(&lib, &albums, &album, &ids)?;
    let target = if album.is_some() {
        ts[0]
            .path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default()
    } else {
        ts[0].path.clone()
    };
    // explorer は「/select,"パス"」の形でないと空白を含むパスを読めないので、そのまま渡す。
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", target.display()))
        .spawn()
        .map_err(err)?;
    Ok(())
}
