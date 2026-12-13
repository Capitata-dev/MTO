//! FFmpeg を別のプログラムとして呼んで変換する。変換結果は PC 側にキャッシュして使い回す。
//!
//! - FFmpeg は LGPL 版を使う（GPL 版は同梱しない）。見つけた FFmpeg が GPL 版なら知らせる。
//!   配布物には `scripts\fetch-ffmpeg.ps1` で取ってきたものを、プログラムの隣の `ffmpeg\` に入れる。
//! - 原本は書き換えない。書きかけは `.part` に書き、終わってから名前を変える。
//! - キャッシュの鍵は「原本のパス・大きさ・更新日時 + 変換の条件」。原本が変われば作り直す。

use crate::format::{Codec, Encode};
use crate::library::Track;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

/// 見つけた FFmpeg。
#[derive(Debug, Clone)]
pub struct Ffmpeg {
    pub path: PathBuf,
    /// `ffmpeg -version` の1行目。
    pub version: String,
    /// `--enable-gpl` 付きでビルドされているか。
    pub is_gpl: bool,
}

impl Ffmpeg {
    /// FFmpeg を探す。順番: 指定されたパス → 環境変数 `MTO_FFMPEG` → 実行ファイルの隣の `ffmpeg\ffmpeg.exe` → PATH。
    pub fn find(explicit: Option<&Path>) -> io::Result<Self> {
        let exe = if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(p) = explicit {
            candidates.push(p.to_path_buf());
        }
        if let Some(p) = std::env::var_os("MTO_FFMPEG") {
            candidates.push(PathBuf::from(p));
        }
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
        {
            candidates.push(dir.join("ffmpeg").join(exe));
            candidates.push(dir.join(exe));
        }
        if let Some(paths) = std::env::var_os("PATH") {
            candidates.extend(std::env::split_paths(&paths).map(|d| d.join(exe)));
        }
        for c in candidates {
            if c.is_file() {
                return Self::probe(&c);
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            crate::msg!(
                "FFmpeg が見つかりません。--ffmpeg で場所を指定するか、MTO_FFMPEG に設定してください",
                "FFmpeg not found. Set its location with --ffmpeg or MTO_FFMPEG."
            ),
        ))
    }

    fn probe(path: &Path) -> io::Result<Self> {
        let out = ffmpeg_command(path)
            .args(["-hide_banner", "-version"])
            .stdin(Stdio::null())
            .output()?;
        let text = String::from_utf8_lossy(&out.stdout);
        Ok(Self {
            path: path.to_path_buf(),
            version: text.lines().next().unwrap_or("").to_string(),
            is_gpl: text.contains("--enable-gpl"),
        })
    }

    /// FFmpeg に渡す引数を作る（テストしやすいよう分けてある）。
    /// `meta` があれば、元のタグは使わずにその値を書く（直して読んだタグを渡すとき）。
    pub fn args(
        src: &Path,
        dst: &Path,
        e: &Encode,
        meta: Option<&[(String, String)]>,
    ) -> Vec<String> {
        let mut a: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        a.push(src.to_string_lossy().into_owned());
        match meta {
            None => a.extend(["-map", "0:a:0", "-map_metadata", "0"].map(String::from)),
            Some(m) => {
                a.extend(["-map", "0:a:0", "-map_metadata", "-1"].map(String::from));
                for (k, v) in m {
                    a.extend(["-metadata".into(), format!("{k}={v}")]);
                }
            }
        }

        // カバー画像は、入れられる形式だけ写す（Opus の ogg には FFmpeg からは入れられない）。
        let keep_cover = matches!(e.codec, Codec::Flac | Codec::Mp3 | Codec::Aac);
        if keep_cover {
            a.extend(
                [
                    "-map",
                    "0:v?",
                    "-c:v",
                    "copy",
                    "-disposition:v",
                    "attached_pic",
                ]
                .map(String::from),
            );
        } else {
            a.push("-vn".into());
        }

        match e.codec {
            Codec::Mp3 => {
                a.extend(["-c:a", "libmp3lame"].map(String::from));
                a.extend(["-b:a".into(), format!("{}k", e.bitrate_kbps.unwrap_or(320))]);
                a.extend(["-id3v2_version", "3"].map(String::from));
            }
            Codec::Aac => {
                a.extend(["-c:a", "aac"].map(String::from));
                a.extend(["-b:a".into(), format!("{}k", e.bitrate_kbps.unwrap_or(256))]);
                a.extend(["-movflags", "+faststart"].map(String::from));
            }
            Codec::Opus => {
                a.extend(["-c:a", "libopus"].map(String::from));
                a.extend(["-b:a".into(), format!("{}k", e.bitrate_kbps.unwrap_or(160))]);
                a.extend(["-vbr", "on"].map(String::from));
            }
            _ => {
                a.extend(["-c:a", "flac", "-compression_level", "5"].map(String::from));
                match e.bit_depth {
                    Some(24) => a.extend(
                        ["-sample_fmt", "s32", "-bits_per_raw_sample", "24"].map(String::from),
                    ),
                    Some(_) => a.extend(["-sample_fmt", "s16"].map(String::from)),
                    None => {}
                }
            }
        }
        if let Some(r) = e.sample_rate {
            // レートを変えるときは、FFmpeg の標準の変換器（swr）を長めのフィルターで使う。
            // 上げるときも下げるときも、聞こえる帯域の端まで平らに保つため。
            a.extend(
                [
                    "-af",
                    "aresample=filter_size=64:phase_shift=10:cutoff=0.97:dither_method=triangular",
                ]
                .map(String::from),
            );
            a.extend(["-ar".into(), r.to_string()]);
        }
        // 出力の形式は拡張子ではなく明示する（書きかけは .part なので）。
        let fmt = match e.codec {
            Codec::Mp3 => "mp3",
            Codec::Aac => "ipod",
            Codec::Opus => "ogg",
            _ => "flac",
        };
        a.extend(["-f".into(), fmt.into()]);
        a.push(dst.to_string_lossy().into_owned());
        a
    }

    /// 変換する。失敗したら、FFmpeg のエラー出力を返す。
    pub fn encode(
        &self,
        src: &Path,
        dst: &Path,
        e: &Encode,
        meta: Option<&[(String, String)]>,
    ) -> io::Result<()> {
        let out = ffmpeg_command(&self.path)
            .args(Self::args(src, dst, e, meta))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()?;
        if out.status.success() {
            Ok(())
        } else {
            let msg = String::from_utf8_lossy(&out.stderr);
            Err(io::Error::other(crate::msg!(
                "FFmpeg が失敗しました: {}",
                "FFmpeg failed: {}",
                msg.trim()
            )))
        }
    }

    /// 再生のために、曲を 32 bit 浮動小数・2ch・`rate` Hz の PCM にほどく引数。
    /// 出力は標準出力に流す。`start_ms` から始める。
    pub fn decode_args(src: &Path, start_ms: u64, rate: u32) -> Vec<String> {
        let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostdin"]
            .map(String::from)
            .to_vec();
        if start_ms > 0 {
            a.extend(["-ss".into(), format!("{:.3}", start_ms as f64 / 1000.0)]);
        }
        a.extend([
            "-i".into(),
            src.to_string_lossy().into_owned(),
            "-vn".into(),
            "-map".into(),
            "0:a:0".into(),
            "-ac".into(),
            "2".into(),
            "-ar".into(),
            rate.to_string(),
            "-f".into(),
            "f32le".into(),
            "-".into(),
        ]);
        a
    }

    /// 曲をほどき始める。PCM は返した子プロセスの標準出力から読む。
    pub fn decode(&self, src: &Path, start_ms: u64, rate: u32) -> io::Result<std::process::Child> {
        ffmpeg_command(&self.path)
            .args(Self::decode_args(src, start_ms, rate))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
    }
}

/// FFmpeg を呼ぶコマンド。窓のアプリから呼んだときに、黒い画面が出ないようにする。
fn ffmpeg_command(path: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// FFmpeg に渡すタグ（直して読んだ値）。
pub fn metadata_of(track: &Track) -> Vec<(String, String)> {
    let t = &track.tags;
    let e = &track.extra;
    let mut m = Vec::new();
    let mut put = |k: &str, v: Option<String>| {
        if let Some(v) = v {
            m.push((k.to_string(), v));
        }
    };
    let pair = |n: Option<u32>, total: Option<u32>| {
        n.map(|n| match total {
            Some(t) => format!("{n}/{t}"),
            None => n.to_string(),
        })
    };
    put("title", t.title.clone());
    put("artist", t.artist.clone());
    put("album", t.album.clone());
    put("album_artist", t.album_artist.clone());
    put("track", pair(t.track, e.track_total));
    put("disc", pair(t.disc, e.disc_total));
    put("date", e.date.clone());
    put("genre", e.genre.clone());
    put("composer", e.composer.clone());
    if t.compilation {
        put("compilation", Some("1".into()));
    }
    m
}

/// 変換結果の置き場所。
pub struct TranscodeCache {
    dir: PathBuf,
    ffmpeg: Ffmpeg,
}

/// 64bit の FNV-1a。Rust の版が変わっても同じ値になる（キャッシュの鍵に使う）。
fn fnv1a(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

impl TranscodeCache {
    pub fn new(dir: PathBuf, ffmpeg: Ffmpeg) -> io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir, ffmpeg })
    }

    /// 既定の置き場所（Windows は `%LOCALAPPDATA%\MusicTakeOut\cache\transcode`）。
    pub fn default_dir() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from))
            .unwrap_or_else(std::env::temp_dir);
        base.join("MusicTakeOut").join("cache").join("transcode")
    }

    pub fn ffmpeg(&self) -> &Ffmpeg {
        &self.ffmpeg
    }

    /// 置き場所にあるファイルの合計の大きさ（バイト）。
    pub fn size_of_dir(dir: &Path) -> u64 {
        Self::entries(dir).iter().map(|e| e.1).sum()
    }

    /// 置き場所のファイルを全部消す。消した量（バイト）を返す。
    pub fn clear_dir(dir: &Path) -> u64 {
        Self::entries(dir)
            .into_iter()
            .filter(|(p, _, _)| std::fs::remove_file(p).is_ok())
            .map(|e| e.1)
            .sum()
    }

    /// 合計が `max_bytes` を超えていたら、最後に使った時刻の古いものから消す。
    pub fn prune_dir(dir: &Path, max_bytes: u64) {
        let mut v = Self::entries(dir);
        let mut total: u64 = v.iter().map(|e| e.1).sum();
        v.sort_by_key(|e| e.2);
        for (p, size, _) in v {
            if total <= max_bytes {
                break;
            }
            if std::fs::remove_file(&p).is_ok() {
                total -= size;
            }
        }
    }

    /// (パス, 大きさ, 最後に使った時刻)。書きかけの `.part` は数えない。
    fn entries(dir: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        rd.flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                let p = e.path();
                if !m.is_file() || p.to_string_lossy().ends_with(".part") {
                    return None;
                }
                Some((p, m.len(), m.modified().unwrap_or(UNIX_EPOCH)))
            })
            .collect()
    }

    /// キャッシュのファイル名。
    pub fn key(track: &Track, e: &Encode) -> String {
        let mtime = track
            .modified
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let src = format!(
            "{}|{}|{}|{}",
            track.path.to_string_lossy(),
            track.size,
            mtime,
            e.tag()
        ) + if track.tags_repaired { "|tags1" } else { "" };
        format!("{:016x}.{}", fnv1a(src.as_bytes()), e.extension())
    }

    /// 変換済みのファイルがキャッシュにあるか。
    pub fn is_cached(&self, track: &Track, e: &Encode) -> bool {
        self.dir.join(Self::key(track, e)).is_file()
    }

    /// 変換済みのファイルを返す。なければ変換して作る。2つめは今回変換したかどうか。
    pub fn get_or_encode(&self, track: &Track, e: &Encode) -> io::Result<(PathBuf, bool)> {
        let path = self.dir.join(Self::key(track, e));
        if path.is_file() {
            // 使った印に更新時刻を今にする（上限を超えたとき、古いものから消すため）。
            if let Ok(f) = std::fs::File::options().append(true).open(&path) {
                let _ = f.set_modified(std::time::SystemTime::now());
            }
            return Ok((path, false));
        }
        let part = path.with_extension(format!("{}.part", e.extension()));
        let _ = std::fs::remove_file(&part);
        let meta = track.tags_repaired.then(|| metadata_of(track));
        match self.ffmpeg.encode(&track.path, &part, e, meta.as_deref()) {
            Ok(()) => {
                std::fs::rename(&part, &path)?;
                Ok((path, true))
            }
            Err(err) => {
                let _ = std::fs::remove_file(&part);
                Err(err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prune_removes_oldest_first() {
        use std::time::Duration;
        let dir = std::env::temp_dir().join(format!("mto-cache-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = std::time::SystemTime::now();
        for (i, name) in ["a.flac", "b.flac", "c.flac"].iter().enumerate() {
            let p = dir.join(name);
            std::fs::write(&p, vec![0u8; 100]).unwrap();
            let f = std::fs::File::options().append(true).open(&p).unwrap();
            f.set_modified(now - Duration::from_secs(100 - i as u64 * 10))
                .unwrap();
        }
        std::fs::write(dir.join("d.flac.part"), vec![0u8; 50]).unwrap();
        assert_eq!(TranscodeCache::size_of_dir(&dir), 300);
        TranscodeCache::prune_dir(&dir, 200);
        assert!(!dir.join("a.flac").exists());
        assert!(dir.join("b.flac").exists() && dir.join("c.flac").exists());
        assert_eq!(TranscodeCache::clear_dir(&dir), 200);
        assert_eq!(TranscodeCache::size_of_dir(&dir), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn decode_args_seek_before_input_and_stream_pcm() {
        let a = Ffmpeg::decode_args(Path::new("a.flac"), 61_500, 48_000).join(" ");
        assert_eq!(
            a,
            "-hide_banner -loglevel error -nostdin -ss 61.500 -i a.flac -vn -map 0:a:0 -ac 2 -ar 48000 -f f32le -"
        );
        let b = Ffmpeg::decode_args(Path::new("a.flac"), 0, 44_100).join(" ");
        assert!(!b.contains("-ss"));
    }

    #[test]
    fn flac_24bit_args() {
        let e = Encode {
            codec: Codec::Flac,
            sample_rate: Some(176_400),
            bit_depth: Some(24),
            bitrate_kbps: None,
        };
        let a = Ffmpeg::args(Path::new("in.dsf"), Path::new("out.part"), &e, None).join(" ");
        assert!(a.contains("-c:a flac"), "{a}");
        assert!(a.contains("-sample_fmt s32 -bits_per_raw_sample 24"), "{a}");
        assert!(a.contains("-ar 176400"), "{a}");
        assert!(a.contains("-map 0:v? -c:v copy"), "カバーを写す: {a}");
        assert!(a.ends_with("-f flac out.part"), "{a}");
    }

    #[test]
    fn opus_drops_cover() {
        let e = Encode {
            codec: Codec::Opus,
            sample_rate: None,
            bit_depth: None,
            bitrate_kbps: Some(160),
        };
        let a = Ffmpeg::args(Path::new("in.flac"), Path::new("o"), &e, None).join(" ");
        assert!(
            a.contains("-vn") && a.contains("-c:a libopus -b:a 160k"),
            "{a}"
        );
    }

    #[test]
    fn cache_key_changes_with_conditions() {
        let t = crate::library::Track {
            path: "a.flac".into(),
            rel_path: "a.flac".into(),
            format: crate::library::AudioFormat::Flac,
            size: 10,
            modified: None,
            tags: Default::default(),
            duration_ms: 0,
            sample_rate: None,
            bit_depth: None,
            channels: None,
            tag_error: None,
            extra: Default::default(),
            tags_repaired: false,
            key: None,
        };
        let a = Encode {
            codec: Codec::Flac,
            sample_rate: Some(96_000),
            bit_depth: Some(24),
            bitrate_kbps: None,
        };
        let b = Encode {
            sample_rate: Some(48_000),
            ..a.clone()
        };
        assert_ne!(TranscodeCache::key(&t, &a), TranscodeCache::key(&t, &b));
        assert_eq!(
            TranscodeCache::key(&t, &a),
            TranscodeCache::key(&t, &a.clone())
        );
        assert!(TranscodeCache::key(&t, &a).ends_with(".flac"));
    }
}
