//! 曲の手がかり：音声の中身から求める、タグや場所によらない値（docs/identity.md）。
//!
//! - FLAC：STREAMINFO の MD5（`flac-md5:<16 進>`）。0 のときは下の SHA-256。
//! - そのほか：タグを除いた音声の部分の SHA-256（`sha256:<16 進>`）。
//!
//! タグを書き換えても、名前を変えても、別のフォルダーへ移しても変わらない。

use crate::library::AudioFormat;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// 曲の手がかり。読めなければ None。
pub fn audio_key(path: &Path, format: AudioFormat) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    if format == AudioFormat::Flac
        && let Some(md5) = flac_md5(&mut f)
    {
        return Some(format!("flac-md5:{}", hex(&md5)));
    }
    let digest = match format {
        AudioFormat::Flac => flac_frames(&mut f, len),
        AudioFormat::Wav => riff_chunk(&mut f, len, false, b"data"),
        AudioFormat::Aiff => riff_chunk(&mut f, len, true, b"SSND"),
        AudioFormat::M4a | AudioFormat::Alac => mp4_mdat(&mut f, len),
        AudioFormat::Opus | AudioFormat::Vorbis => ogg_audio(&mut f),
        AudioFormat::Dsf => dsf_data(&mut f),
        AudioFormat::Mp3
        | AudioFormat::Aac
        | AudioFormat::WavPack
        | AudioFormat::Ape
        | AudioFormat::Dff => untagged(&mut f, len, format == AudioFormat::Mp3),
    }
    .ok()??;
    Some(format!("sha256:{}", hex(&digest)))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `f` の `start` から `len` バイトの SHA-256。
fn hash_range(f: &mut File, start: u64, len: u64) -> io::Result<[u8; 32]> {
    f.seek(SeekFrom::Start(start))?;
    let mut h = Sha256::new();
    let mut take = f.take(len);
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = take.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().into())
}

/// FLAC の STREAMINFO の MD5。0 なら None。
fn flac_md5(f: &mut File) -> Option<[u8; 16]> {
    let mut b = [0u8; 42];
    f.seek(SeekFrom::Start(0)).ok()?;
    f.read_exact(&mut b).ok()?;
    // "fLaC"、メタデータのヘッダー（4 バイト、種類 0 が STREAMINFO）、STREAMINFO（34 バイト）。
    if &b[0..4] != b"fLaC" || b[4] & 0x7f != 0 {
        return None;
    }
    let md5: [u8; 16] = b[26..42].try_into().ok()?;
    (md5 != [0; 16]).then_some(md5)
}

/// FLAC のメタデータ（タグとジャケットを含む）のあとの、フレームの部分。
fn flac_frames(f: &mut File, len: u64) -> io::Result<Option<[u8; 32]>> {
    f.seek(SeekFrom::Start(0))?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic)?;
    if &magic != b"fLaC" {
        return Ok(None);
    }
    let mut pos = 4u64;
    loop {
        let mut h = [0u8; 4];
        f.read_exact(&mut h)?;
        let size = u32::from_be_bytes([0, h[1], h[2], h[3]]) as u64;
        pos += 4 + size;
        if h[0] & 0x80 != 0 {
            break;
        }
        f.seek(SeekFrom::Start(pos))?;
    }
    if pos > len {
        return Ok(None);
    }
    hash_range(f, pos, len - pos).map(Some)
}

/// RIFF（WAV）か IFF（AIFF、ビッグエンディアン）の、名前が `id` のチャンクの中身。
fn riff_chunk(f: &mut File, len: u64, big: bool, id: &[u8; 4]) -> io::Result<Option<[u8; 32]>> {
    let mut pos = 12u64;
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos))?;
        let mut h = [0u8; 8];
        f.read_exact(&mut h)?;
        let n = [h[4], h[5], h[6], h[7]];
        let size = if big {
            u32::from_be_bytes(n)
        } else {
            u32::from_le_bytes(n)
        } as u64;
        let body = pos + 8;
        if &h[0..4] == id {
            return hash_range(f, body, size.min(len.saturating_sub(body))).map(Some);
        }
        pos = body + size + (size & 1);
    }
    Ok(None)
}

/// MP4（M4A）の `mdat` ボックスの中身。
fn mp4_mdat(f: &mut File, len: u64) -> io::Result<Option<[u8; 32]>> {
    let mut pos = 0u64;
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos))?;
        let mut h = [0u8; 8];
        f.read_exact(&mut h)?;
        let mut size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let mut head = 8u64;
        if size == 1 {
            let mut big = [0u8; 8];
            f.read_exact(&mut big)?;
            size = u64::from_be_bytes(big);
            head = 16;
        } else if size == 0 {
            size = len - pos;
        }
        if size < head {
            return Ok(None);
        }
        if &h[4..8] == b"mdat" {
            let body = pos + head;
            return hash_range(f, body, (size - head).min(len.saturating_sub(body))).map(Some);
        }
        pos += size;
    }
    Ok(None)
}

/// Ogg（Vorbis、Opus）の、音声のページの中身。ヘッダー（タグを含む）のページは
/// グラニュール位置が 0 なので、それ以外のページだけをつなぐ。ページの通し番号や CRC は使わない
/// （タグを書き換えると変わるため）。
fn ogg_audio(f: &mut File) -> io::Result<Option<[u8; 32]>> {
    f.seek(SeekFrom::Start(0))?;
    let mut r = io::BufReader::new(f);
    let mut h = Sha256::new();
    let mut any = false;
    loop {
        let mut head = [0u8; 27];
        match r.read_exact(&mut head) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e),
        }
        if &head[0..4] != b"OggS" {
            return Ok(None);
        }
        let granule = u64::from_le_bytes(head[6..14].try_into().unwrap());
        let mut segs = vec![0u8; head[26] as usize];
        r.read_exact(&mut segs)?;
        let size: usize = segs.iter().map(|&s| s as usize).sum();
        let mut body = vec![0u8; size];
        r.read_exact(&mut body)?;
        if granule != 0 {
            h.update(&body);
            any = true;
        }
    }
    Ok(any.then(|| h.finalize().into()))
}

/// DSF の `data` チャンクの中身。
fn dsf_data(f: &mut File) -> io::Result<Option<[u8; 32]>> {
    f.seek(SeekFrom::Start(0))?;
    let mut b = [0u8; 28];
    f.read_exact(&mut b)?;
    if &b[0..4] != b"DSD " {
        return Ok(None);
    }
    // DSD チャンク（28 バイト）、fmt チャンク（大きさは 12 バイト目から）、data チャンク。
    let fmt = u64::from_le_bytes(b[4..12].try_into().unwrap());
    f.seek(SeekFrom::Start(fmt))?;
    let mut c = [0u8; 12];
    f.read_exact(&mut c)?;
    let fmt_size = u64::from_le_bytes(c[4..12].try_into().unwrap());
    let data = fmt + fmt_size;
    f.seek(SeekFrom::Start(data))?;
    f.read_exact(&mut c)?;
    if &c[0..4] != b"data" {
        return Ok(None);
    }
    let size = u64::from_le_bytes(c[4..12].try_into().unwrap()).saturating_sub(12);
    hash_range(f, data + 12, size).map(Some)
}

/// 先頭の ID3v2 と、末尾の ID3v1、APEv2、Lyrics3 を除いた残り（MP3、AAC、WavPack、APE、DFF）。
/// MP3 は、先頭の Xing / Info / VBRI のフレーム（再生時間などの情報。タグを書き換えるソフトが
/// 書き直すことがある）も除く。
fn untagged(f: &mut File, len: u64, mp3: bool) -> io::Result<Option<[u8; 32]>> {
    let mut start = 0u64;
    // ID3v2 は続けて複数あることがある。
    loop {
        f.seek(SeekFrom::Start(start))?;
        let mut h = [0u8; 10];
        if f.read_exact(&mut h).is_err() || &h[0..3] != b"ID3" {
            break;
        }
        let size = h[6..10]
            .iter()
            .fold(0u64, |n, &b| (n << 7) | (b & 0x7f) as u64);
        let footer = if h[5] & 0x10 != 0 { 10 } else { 0 };
        start += 10 + size + footer;
    }
    if mp3 && let Some(n) = vbr_frame_len(f, start)? {
        start += n;
    }
    let mut end = len;
    loop {
        let before = end;
        // ID3v1（128 バイト、"TAG"）。
        if end >= start + 128 {
            let mut t = [0u8; 3];
            f.seek(SeekFrom::Start(end - 128))?;
            f.read_exact(&mut t)?;
            if &t == b"TAG" {
                end -= 128;
            }
        }
        // APEv2 のフッター（32 バイト、"APETAGEX"）。大きさにヘッダーは含まない。
        if end >= start + 32 {
            let mut t = [0u8; 32];
            f.seek(SeekFrom::Start(end - 32))?;
            f.read_exact(&mut t)?;
            if &t[0..8] == b"APETAGEX" {
                let size = u32::from_le_bytes(t[12..16].try_into().unwrap()) as u64;
                let flags = u32::from_le_bytes(t[20..24].try_into().unwrap());
                let header = if flags & 0x8000_0000 != 0 { 32 } else { 0 };
                end = end.saturating_sub(size + header).max(start);
            }
        }
        // Lyrics3 v2（末尾が "LYRICS200"、その前の 6 桁が大きさ）。
        if end >= start + 15 {
            let mut t = [0u8; 15];
            f.seek(SeekFrom::Start(end - 15))?;
            f.read_exact(&mut t)?;
            if &t[6..15] == b"LYRICS200"
                && let Some(size) = std::str::from_utf8(&t[0..6])
                    .ok()
                    .and_then(|s| s.parse::<u64>().ok())
            {
                end = end.saturating_sub(size + 15).max(start);
            }
        }
        if end == before {
            break;
        }
    }
    if end <= start {
        return Ok(None);
    }
    hash_range(f, start, end - start).map(Some)
}

/// `pos` にある MP3 のフレームが Xing / Info / VBRI のフレームなら、その長さ。
fn vbr_frame_len(f: &mut File, pos: u64) -> io::Result<Option<u64>> {
    f.seek(SeekFrom::Start(pos))?;
    let mut h = [0u8; 4];
    if f.read_exact(&mut h).is_err() || h[0] != 0xff || h[1] & 0xe0 != 0xe0 {
        return Ok(None);
    }
    let version = (h[1] >> 3) & 3; // 3: MPEG-1、2: MPEG-2、0: MPEG-2.5
    let layer = (h[1] >> 1) & 3; // 1: Layer III
    if layer != 1 || version == 1 {
        return Ok(None);
    }
    const MPEG1: [u32; 15] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    const MPEG2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let bi = (h[2] >> 4) as usize;
    let si = ((h[2] >> 2) & 3) as usize;
    if bi == 0 || bi == 15 || si == 3 {
        return Ok(None);
    }
    let rate: u32 = match version {
        3 => [44100, 48000, 32000][si],
        2 => [22050, 24000, 16000][si],
        _ => [11025, 12000, 8000][si],
    };
    let bitrate = if version == 3 { MPEG1[bi] } else { MPEG2[bi] } * 1000;
    let coef = if version == 3 { 144 } else { 72 };
    let len = (coef * bitrate / rate + ((h[2] >> 1) & 1) as u32) as usize;
    if len < 40 {
        return Ok(None);
    }
    let mut body = vec![0u8; len - 4];
    if f.read_exact(&mut body).is_err() {
        return Ok(None);
    }
    let has = |m: &[u8]| body.windows(4).take(40).any(|w| w == m);
    Ok((has(b"Xing") || has(b"Info") || has(b"VBRI")).then_some(len as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mto-key-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::File::create(&p).unwrap().write_all(bytes).unwrap();
        p
    }

    fn id3v2(body: &[u8]) -> Vec<u8> {
        let n = body.len() as u32;
        let mut v = b"ID3\x04\x00\x00".to_vec();
        v.extend([
            (n >> 21) as u8 & 0x7f,
            (n >> 14) as u8 & 0x7f,
            (n >> 7) as u8 & 0x7f,
            n as u8 & 0x7f,
        ]);
        v.extend(body);
        v
    }

    #[test]
    fn mp3_key_ignores_tags() {
        let audio = b"\xff\xfb\x90\x00 audio frames".repeat(50);
        let plain = tmp("a.mp3", &audio);
        let mut tagged = id3v2(&[0u8; 300]);
        tagged.extend(&audio);
        let mut v1 = b"TAG".to_vec();
        v1.extend([b' '; 125]);
        tagged.extend(v1);
        let tagged = tmp("b.mp3", &tagged);
        let a = audio_key(&plain, AudioFormat::Mp3).unwrap();
        assert!(a.starts_with("sha256:"));
        assert_eq!(a, audio_key(&tagged, AudioFormat::Mp3).unwrap());
        let other = tmp("c.mp3", &b"\xff\xfb\x90\x00 other frames".repeat(50));
        assert_ne!(a, audio_key(&other, AudioFormat::Mp3).unwrap());
    }

    #[test]
    fn mp3_key_ignores_the_xing_frame() {
        let audio = b"\xff\xfb\x90\x00 audio frames".repeat(50);
        // MPEG-1 Layer III、128 kbps、44.1 kHz のフレームは 417 バイト。
        let mut xing = vec![0xff, 0xfb, 0x90, 0x00];
        xing.extend([0u8; 32]);
        xing.extend(b"Xing");
        xing.resize(417, 0);
        let mut a = xing.clone();
        a.extend(&audio);
        let mut lame = xing;
        lame[100..104].copy_from_slice(b"LAME");
        let mut b = id3v2(&[0u8; 64]);
        b.extend(&lame);
        b.extend(&audio);
        let ka = audio_key(&tmp("a.mp3", &a), AudioFormat::Mp3).unwrap();
        assert_eq!(ka, audio_key(&tmp("b.mp3", &b), AudioFormat::Mp3).unwrap());
        assert_eq!(
            ka,
            audio_key(&tmp("c.mp3", &audio), AudioFormat::Mp3).unwrap()
        );
    }

    #[test]
    fn wav_key_is_the_data_chunk() {
        let wav = |info: &[u8]| {
            let mut v = b"RIFF\0\0\0\0WAVE".to_vec();
            v.extend(b"fmt \x10\0\0\0");
            v.extend([0u8; 16]);
            if !info.is_empty() {
                v.extend(b"LIST");
                v.extend((info.len() as u32).to_le_bytes());
                v.extend(info);
            }
            v.extend(b"data\x08\0\0\0");
            v.extend([1, 2, 3, 4, 5, 6, 7, 8]);
            v
        };
        let a = audio_key(&tmp("a.wav", &wav(b"")), AudioFormat::Wav).unwrap();
        let b = audio_key(
            &tmp("b.wav", &wav(b"INFOINAM\x04\0\0\0abc\0")),
            AudioFormat::Wav,
        )
        .unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn flac_key_is_the_streaminfo_md5() {
        let dir = std::env::temp_dir().join(format!("mto-key-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.flac");
        let mut w = crate::rip::FlacWriter::create(&p, 588).unwrap();
        w.write(&[7u8; 2352]).unwrap();
        w.finish().unwrap();
        let k = audio_key(&p, AudioFormat::Flac).unwrap();
        assert!(k.starts_with("flac-md5:"), "{k}");
        // タグを書いても変わらない。
        let mut c = std::collections::BTreeMap::new();
        c.insert("title".to_string(), "Morning Light".to_string());
        crate::props::write(&p, &c).unwrap();
        assert_eq!(k, audio_key(&p, AudioFormat::Flac).unwrap());
    }
}
