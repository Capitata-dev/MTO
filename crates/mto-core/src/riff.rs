//! WAV の RIFF INFO（`LIST` / `INFO` チャンク）を自分で読む。
//!
//! RIFF INFO には文字コードの決まりがなく、日本のソフトは Shift_JIS で書くことが多い。
//! また、標準の項目（INAM、IART、IPRD…）のほかに、ソフトごとの独自の項目がある。
//! Sony の Music Center は、アルバムアーティストを `IAAT`、曲番号を `TRCK`、ディスク番号を `TPOS` に書く。

use crate::tagtext;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// INFO の値（文字コードを推定して読んだもの）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RiffInfo {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track: Option<u32>,
    pub track_total: Option<u32>,
    pub disc: Option<u32>,
    pub disc_total: Option<u32>,
    pub date: Option<String>,
    pub genre: Option<String>,
    pub composer: Option<String>,
    /// UTF-8 以外の文字コードで書かれていたか（その名前）。
    pub legacy_encoding: Option<&'static str>,
    /// 標準でない項目（IAAT、TRCK、TPOS など）を使ったか。
    pub used_nonstandard: bool,
}

/// `1/25` や `3` を (番号, 総数) にする。
pub fn parse_number_pair(s: &str) -> (Option<u32>, Option<u32>) {
    let mut it = s.split('/');
    let n = it
        .next()
        .and_then(|x| x.trim().parse().ok())
        .filter(|&v| v > 0);
    let t = it
        .next()
        .and_then(|x| x.trim().parse().ok())
        .filter(|&v| v > 0);
    (n, t)
}

/// INFO の生の項目（ID と値のバイト列）を、ファイルに出てくる順に返す。INFO がなければ空。
pub fn read_raw(path: &Path) -> io::Result<Vec<([u8; 4], Vec<u8>)>> {
    let mut f = std::fs::File::open(path)?;
    let mut head = [0u8; 12];
    if f.read_exact(&mut head).is_err() || &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return Ok(Vec::new());
    }
    let file_len = f.metadata()?.len();
    let mut out = Vec::new();
    let mut pos = 12u64;
    while pos + 8 <= file_len {
        f.seek(SeekFrom::Start(pos))?;
        let mut ch = [0u8; 8];
        if f.read_exact(&mut ch).is_err() {
            break;
        }
        let id: [u8; 4] = ch[0..4].try_into().unwrap();
        let size = u32::from_le_bytes(ch[4..8].try_into().unwrap()) as u64;
        if &id == b"LIST" && (4..=16 * 1024 * 1024).contains(&size) {
            let mut body = vec![0u8; size as usize];
            if f.read_exact(&mut body).is_err() {
                break;
            }
            if &body[0..4] == b"INFO" {
                let mut p = 4usize;
                while p + 8 <= body.len() {
                    let sid: [u8; 4] = body[p..p + 4].try_into().unwrap();
                    let len = u32::from_le_bytes(body[p + 4..p + 8].try_into().unwrap()) as usize;
                    let start = p + 8;
                    let end = (start + len).min(body.len());
                    out.push((sid, body[start..end].to_vec()));
                    p = start + len + (len & 1); // 偶数に揃える
                }
            }
        }
        pos += 8 + size + (size & 1);
    }
    Ok(out)
}

/// INFO を書き直す。今ある `LIST` / `INFO` チャンクは消し、新しいものを最後に足す。
/// 値は `enc` で書き、その文字コードで書けない文字があれば、その値だけ UTF-8 で書く。
pub fn write_info(
    path: &Path,
    items: &[([u8; 4], String)],
    enc: &'static encoding_rs::Encoding,
) -> io::Result<()> {
    let data = std::fs::read(path)?;
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            crate::msg!("WAV ではありません", "Not a WAV file"),
        ));
    }
    let mut out = Vec::with_capacity(data.len() + 512);
    out.extend_from_slice(&data[0..12]);
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let end = (pos + 8 + size + (size & 1)).min(data.len());
        let is_info = id == b"LIST"
            && size >= 4
            && pos + 12 <= data.len()
            && &data[pos + 8..pos + 12] == b"INFO";
        if !is_info {
            out.extend_from_slice(&data[pos..end]);
        }
        pos = end;
    }
    if !items.is_empty() {
        let mut body = b"INFO".to_vec();
        for (id, v) in items {
            let (b, _, had_errors) = enc.encode(v);
            let mut b = if had_errors {
                v.as_bytes().to_vec()
            } else {
                b.into_owned()
            };
            b.push(0);
            body.extend_from_slice(id);
            body.extend_from_slice(&(b.len() as u32).to_le_bytes());
            body.extend_from_slice(&b);
            if b.len() % 2 == 1 {
                body.push(0);
            }
        }
        out.extend_from_slice(b"LIST");
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
    }
    let riff_size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&riff_size.to_le_bytes());
    std::fs::write(path, out)
}

/// INFO を読み、文字コードを推定して値にする。INFO がなければ None。
pub fn read_info(path: &Path) -> io::Result<Option<RiffInfo>> {
    let raw = read_raw(path)?;
    if raw.is_empty() {
        return Ok(None);
    }
    // 1つのファイルの INFO は同じ文字コードで書かれているはずなので、まとめて推定する。
    let mut joined = Vec::new();
    for (_, v) in &raw {
        joined.extend_from_slice(v.split(|&b| b == 0).next().unwrap_or(&[]));
        joined.push(b' ');
    }
    let enc = tagtext::guess_encoding(&joined);
    let mut info = RiffInfo {
        legacy_encoding: (enc != encoding_rs::UTF_8 && joined.iter().any(|&b| b >= 0x80))
            .then_some(enc.name()),
        ..Default::default()
    };
    for (id, v) in &raw {
        let s = tagtext::decode_with(v, enc);
        if s.is_empty() {
            continue;
        }
        let val = Some(s.clone());
        match id {
            b"INAM" => info.title = val,
            b"IART" => info.artist = val,
            b"IPRD" => info.album = val,
            b"ICRD" => info.date = val,
            b"IGNR" => info.genre = val,
            b"IMUS" | b"ICMS" => info.composer = info.composer.take().or(val),
            b"ITRK" | b"IPRT" => {
                let (n, t) = parse_number_pair(&s);
                info.track = info.track.or(n);
                info.track_total = info.track_total.or(t);
            }
            // ここから下は標準でない項目（ソフトごとの独自のもの）。
            b"IAAT" | b"IAAR" => {
                info.album_artist = val;
                info.used_nonstandard = true;
            }
            b"TRCK" => {
                let (n, t) = parse_number_pair(&s);
                info.track = info.track.or(n);
                info.track_total = info.track_total.or(t);
                info.used_nonstandard = true;
            }
            b"TPOS" => {
                let (n, t) = parse_number_pair(&s);
                info.disc = n;
                info.disc_total = t;
                info.used_nonstandard = true;
            }
            b"TCOM" => {
                info.composer = info.composer.take().or(val);
                info.used_nonstandard = true;
            }
            _ => {}
        }
    }
    Ok(Some(info))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// テスト用: 無音の WAV に INFO（値は Shift_JIS）を付けて書く。
    pub fn write_wav_with_info(path: &Path, items: &[(&[u8; 4], &str)]) {
        let rate = 44_100u32;
        let data_len = rate / 10 * 4;
        let mut info = b"INFO".to_vec();
        for (id, v) in items {
            let mut b = encoding_rs::SHIFT_JIS.encode(v).0.into_owned();
            b.push(0);
            info.extend_from_slice(*id);
            info.extend_from_slice(&(b.len() as u32).to_le_bytes());
            info.extend_from_slice(&b);
            if b.len() % 2 == 1 {
                info.push(0);
            }
        }
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(4 + 24 + 8 + data_len + 8 + info.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 4).to_le_bytes());
        w.extend_from_slice(&4u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&data_len.to_le_bytes());
        w.resize(w.len() + data_len as usize, 0);
        w.extend_from_slice(b"LIST");
        w.extend_from_slice(&(info.len() as u32).to_le_bytes());
        w.extend_from_slice(&info);
        std::fs::write(path, w).unwrap();
    }

    #[test]
    fn music_center_style_info_is_read() {
        let dir = std::env::temp_dir().join(format!("mto-riff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.wav");
        write_wav_with_info(
            &p,
            &[
                (b"INAM", "うんざり蹴ったり"),
                (b"IAAT", "Various Artists"),
                (b"IART", "KOHTA YAMAMOTO"),
                (
                    b"IPRD",
                    "86 -エイティシックス- オリジナル・サウンドトラック [Disc 2]",
                ),
                (b"IGNR", "アニメ"),
                (b"TRCK", "3/25"),
                (b"TPOS", "2/2"),
            ],
        );
        let info = read_info(&p).unwrap().unwrap();
        assert_eq!(info.title.as_deref(), Some("うんざり蹴ったり"));
        assert_eq!(info.album_artist.as_deref(), Some("Various Artists"));
        assert_eq!(
            info.album.as_deref(),
            Some("86 -エイティシックス- オリジナル・サウンドトラック [Disc 2]")
        );
        assert_eq!(info.genre.as_deref(), Some("アニメ"));
        assert_eq!(
            (info.track, info.track_total, info.disc, info.disc_total),
            (Some(3), Some(25), Some(2), Some(2))
        );
        assert_eq!(info.legacy_encoding, Some("Shift_JIS"));
        assert!(info.used_nonstandard);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn number_pairs() {
        assert_eq!(parse_number_pair("1/25"), (Some(1), Some(25)));
        assert_eq!(parse_number_pair("7"), (Some(7), None));
        assert_eq!(parse_number_pair("0"), (None, None));
        assert_eq!(parse_number_pair("x"), (None, None));
    }
}
