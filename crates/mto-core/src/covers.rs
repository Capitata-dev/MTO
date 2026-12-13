//! アルバムのジャケットを探して、画面に出す小さな画像（JPEG）にする。
//!
//! 探す順番: 曲に埋め込まれた画像（最初の数曲）→ アルバムのフォルダの画像ファイル。
//! 作った画像は PC のキャッシュに置き、次からはそれを使う。見つからなかったことも覚える。

use crate::library::{AlbumInfo, Library};
use lofty::file::TaggedFileExt;
use lofty::picture::PictureType;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// フォルダの中で、ジャケットとして使う画像ファイルの名前（拡張子なし、小文字）。
const FOLDER_NAMES: &[&str] = &["cover", "folder", "front", "album", "albumart", "jacket"];

fn fnv1a(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// 既定の置き場所（`%LOCALAPPDATA%\MusicTakeOut\cache\covers`）。
pub fn default_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("MusicTakeOut").join("cache").join("covers")
}

/// 曲に埋め込まれた画像を取り出す。表紙（Front cover）を優先し、なければ最初の画像。
pub fn embedded_picture(path: &Path) -> Option<Vec<u8>> {
    let file = lofty::read_from_path(path).ok()?;
    let mut any = None;
    for tag in file.tags() {
        for p in tag.pictures() {
            if p.pic_type() == PictureType::CoverFront {
                return Some(p.data().to_vec());
            }
            if any.is_none() {
                any = Some(p.data().to_vec());
            }
        }
    }
    any
}

/// アルバムのフォルダにある画像ファイルを探す。
fn folder_picture(dir: &Path) -> Option<Vec<u8>> {
    let mut best: Option<(usize, PathBuf)> = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        let ext = p
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
            continue;
        }
        let stem = p
            .file_stem()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if let Some(rank) = FOLDER_NAMES.iter().position(|n| stem.starts_with(n))
            && best.as_ref().is_none_or(|(r, _)| rank < *r)
        {
            best = Some((rank, p));
        }
    }
    std::fs::read(best?.1).ok()
}

/// 画像を正方形に切り抜いて縮め、JPEG にする。
pub fn thumbnail_jpeg(src: &[u8], size: u32) -> Option<Vec<u8>> {
    let img = image::load_from_memory(src).ok()?;
    let thumb = img
        .resize_to_fill(size, size, image::imageops::FilterType::Lanczos3)
        .to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86)
        .encode_image(&thumb)
        .ok()?;
    Some(out)
}

/// ジャケットのキャッシュ。
pub struct CoverCache {
    dir: PathBuf,
    size: u32,
}

impl CoverCache {
    pub fn new(dir: PathBuf, size: u32) -> io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir, size })
    }

    fn key(&self, lib: &Library, album: &AlbumInfo) -> String {
        let first = album.track_indexes.first().map(|&i| &lib.tracks[i]);
        let (path, mtime) = first
            .map(|t| {
                let m = t
                    .modified
                    .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                (t.path.to_string_lossy().into_owned(), m)
            })
            .unwrap_or_default();
        format!(
            "{:016x}",
            // 曲数も入れる。取り込みの途中で「なし」と覚えても、曲が増えたら探し直す。
            fnv1a(
                format!(
                    "{path}|{mtime}|{}|{}|{}",
                    album.key,
                    album.track_indexes.len(),
                    self.size
                )
                .as_bytes()
            )
        )
    }

    /// アプリの中だけで使うジャケット（MusicBrainz で見つけたもの・自分で選んだもの）の置き場所。
    /// アルバムのフォルダーごとに1枚。
    fn custom_path(&self, folder: &Path) -> PathBuf {
        let k = fnv1a(folder.to_string_lossy().to_lowercase().as_bytes());
        self.dir.join("custom").join(format!("{k:016x}.jpg"))
    }

    /// 差し替えたジャケットを、移ったフォルダーに付け替える。
    pub fn move_custom(&self, from: &Path, to: &Path) -> io::Result<()> {
        let (a, b) = (self.custom_path(from), self.custom_path(to));
        if a.exists() && !b.exists() {
            std::fs::rename(a, b)?;
        }
        Ok(())
    }

    /// フォルダーのジャケットを差し替える（画像は 600px の JPEG にして持つ）。
    pub fn set_custom(&self, folder: &Path, image: &[u8]) -> io::Result<()> {
        let jpg = thumbnail_jpeg(image, 600).ok_or_else(|| {
            io::Error::other(crate::msg!("画像を読めません", "Can’t read the image"))
        })?;
        let p = self.custom_path(folder);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(p, jpg)
    }

    /// 差し替えたジャケット（あれば）。
    pub fn custom(&self, folder: &Path) -> Option<Vec<u8>> {
        std::fs::read(self.custom_path(folder)).ok()
    }

    /// アルバムの小さなジャケット。なければ None。
    pub fn get(&self, lib: &Library, album: &AlbumInfo) -> Option<Vec<u8>> {
        let folder = album
            .track_indexes
            .first()
            .and_then(|&i| lib.tracks[i].path.parent());
        if let Some(src) = folder.and_then(|f| self.custom(f)) {
            return thumbnail_jpeg(&src, self.size);
        }
        let key = self.key(lib, album);
        let jpg = self.dir.join(format!("{key}.jpg"));
        let none = self.dir.join(format!("{key}.none"));
        if let Ok(b) = std::fs::read(&jpg) {
            return Some(b);
        }
        if none.exists() {
            return None;
        }
        let tracks: Vec<&crate::library::Track> = album
            .track_indexes
            .iter()
            .map(|&i| &lib.tracks[i])
            .collect();
        let src = tracks
            .iter()
            .take(3)
            .find_map(|t| embedded_picture(&t.path))
            .or_else(|| {
                tracks
                    .first()
                    .and_then(|t| t.path.parent())
                    .and_then(folder_picture)
            });
        match src.and_then(|s| thumbnail_jpeg(&s, self.size)) {
            Some(b) => {
                let _ = std::fs::write(&jpg, &b);
                Some(b)
            }
            None => {
                let _ = std::fs::write(&none, b"");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_is_square_jpeg() {
        let img = image::RgbImage::from_fn(400, 200, |x, _| image::Rgb([(x % 255) as u8, 80, 160]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let jpg = thumbnail_jpeg(&png, 64).unwrap();
        assert_eq!(&jpg[0..2], &[0xFF, 0xD8], "JPEG の始まり");
        let back = image::load_from_memory(&jpg).unwrap();
        assert_eq!((back.width(), back.height()), (64, 64));
    }

    #[test]
    fn folder_picture_prefers_cover_over_others() {
        let dir = std::env::temp_dir().join(format!("mto-cover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("back.jpg"), b"back").unwrap();
        std::fs::write(dir.join("Folder.jpg"), b"folder").unwrap();
        std::fs::write(dir.join("Cover.JPG"), b"cover").unwrap();
        assert_eq!(folder_picture(&dir).unwrap(), b"cover");
        let _ = std::fs::remove_dir_all(dir);
    }
}
