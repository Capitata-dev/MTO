//! CD の目次（TOC）と、MusicBrainz の Disc ID。
//!
//! Disc ID の計算は MusicBrainz の公開している手順どおり
//! （https://musicbrainz.org/doc/Disc_ID_Calculation）。libdiscid は使わず、ここで計算する。

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha1::{Digest, Sha1};

/// 1秒は 75 セクタ。1セクタは 2352 バイト（16bit・2ch・44.1kHz で 588 サンプル）。
pub const SECTORS_PER_SECOND: u32 = 75;
pub const SECTOR_BYTES: usize = 2352;
pub const SAMPLES_PER_SECTOR: usize = 588;
/// 最初の曲の前にある 2 秒（150 セクタ）。TOC のアドレスはこれを足した値で表す。
pub const PREGAP: u32 = 150;
/// エンハンスド CD で、最後のデータトラックの前に空いている分（11400 セクタ）。
pub const DATA_TRACK_GAP: u32 = 11_400;

/// CD の目次。アドレスはすべて LBA（0 始まりのセクタ番号、2 秒の前置きは含まない）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toc {
    pub first_track: u8,
    /// 音楽の最後のトラック（後ろにデータトラックがあればその前）。
    pub last_track: u8,
    /// 各トラックの始まり（first_track から順に）。
    pub starts: Vec<u32>,
    /// 音楽の終わり（リードアウト、またはデータトラックの前の切れ目）。
    pub lead_out: u32,
}

/// TOC に並ぶ1行（OS から読んだまま）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TocEntry {
    pub number: u8,
    pub lba: u32,
    pub is_data: bool,
}

impl Toc {
    /// OS から読んだ行（リードアウトを除く）とリードアウトの位置から、音楽部分の目次を作る。
    /// 先頭のデータトラック（CD-ROM の混在盤）は飛ばし、末尾のデータトラックは切り落とす。
    pub fn from_entries(entries: &[TocEntry], lead_out: u32) -> Option<Toc> {
        let audio: Vec<&TocEntry> = entries.iter().filter(|e| !e.is_data).collect();
        let first = audio.first()?;
        let last = audio.last()?;
        // 音楽の後ろにデータトラックがあれば、そこから 11400 セクタ前が音楽の終わり。
        let data_after = entries.iter().find(|e| e.is_data && e.number > last.number);
        let end = match data_after {
            Some(d) => d.lba.saturating_sub(DATA_TRACK_GAP),
            None => lead_out,
        };
        Some(Toc {
            first_track: first.number,
            last_track: last.number,
            starts: audio.iter().map(|e| e.lba).collect(),
            lead_out: end,
        })
    }

    pub fn track_count(&self) -> usize {
        self.starts.len()
    }

    /// トラック（1 から）のセクタの範囲 `[start, end)`。
    pub fn track_range(&self, number: u8) -> Option<(u32, u32)> {
        let i = number.checked_sub(self.first_track)? as usize;
        let start = *self.starts.get(i)?;
        let end = self.starts.get(i + 1).copied().unwrap_or(self.lead_out);
        Some((start, end))
    }

    /// トラックの長さ（秒）。
    pub fn track_seconds(&self, number: u8) -> Option<f64> {
        let (s, e) = self.track_range(number)?;
        Some((e - s) as f64 / SECTORS_PER_SECOND as f64)
    }

    /// 全体の長さ（秒）。
    pub fn total_seconds(&self) -> f64 {
        (self.lead_out - self.starts.first().copied().unwrap_or(0)) as f64
            / SECTORS_PER_SECOND as f64
    }

    /// MusicBrainz の Disc ID（28 文字）。
    pub fn musicbrainz_id(&self) -> String {
        let mut text = format!("{:02X}{:02X}", self.first_track, self.last_track);
        text.push_str(&format!("{:08X}", self.lead_out + PREGAP));
        for i in 0..99 {
            let v = self.starts.get(i).map(|s| s + PREGAP).unwrap_or(0);
            text.push_str(&format!("{v:08X}"));
        }
        let digest = Sha1::digest(text.as_bytes());
        STANDARD
            .encode(digest)
            .replace('+', ".")
            .replace('/', "_")
            .replace('=', "-")
    }

    /// MusicBrainz の検索に渡す TOC（`1 10 206535 150 18901 …`、空白で区切る）。
    /// Disc ID が登録されていなくても、近い長さの盤を探してもらえる。
    pub fn musicbrainz_toc(&self) -> String {
        let mut parts = vec![
            self.first_track.to_string(),
            self.last_track.to_string(),
            (self.lead_out + PREGAP).to_string(),
        ];
        parts.extend(self.starts.iter().map(|s| (s + PREGAP).to_string()));
        parts.join(" ")
    }

    /// CDDB（freedb）の Disc ID（8 桁の 16 進小文字）。
    pub fn cddb_id(&self) -> String {
        let sum: u32 = self
            .starts
            .iter()
            .map(|&s| digit_sum((s + PREGAP) / SECTORS_PER_SECOND))
            .sum();
        let first_sec = self
            .starts
            .first()
            .map(|&s| (s + PREGAP) / SECTORS_PER_SECOND)
            .unwrap_or(0);
        let lead_sec = (self.lead_out + PREGAP) / SECTORS_PER_SECOND;
        let total = lead_sec.saturating_sub(first_sec);
        let id = ((sum % 0xff) << 24) | (total << 8) | (self.starts.len() as u32);
        format!("{id:08x}")
    }

    /// CDDB の `cddb query` に渡す引数（`<discid> <曲数> <開始フレーム…> <全体の秒数>`）。
    pub fn cddb_query(&self) -> String {
        let mut parts = Vec::with_capacity(self.starts.len() + 3);
        parts.push(self.cddb_id());
        parts.push(self.starts.len().to_string());
        parts.extend(self.starts.iter().map(|&s| (s + PREGAP).to_string()));
        parts.push(((self.lead_out + PREGAP) / SECTORS_PER_SECOND).to_string());
        parts.join(" ")
    }
}

fn digit_sum(mut n: u32) -> u32 {
    let mut sum = 0;
    while n > 0 {
        sum += n % 10;
        n /= 10;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// libdiscid の試験（test_put）と同じ盤。
    fn sample() -> Toc {
        let offsets = [
            150, 18901, 39738, 59557, 79152, 100126, 124833, 147278, 166336, 182560,
        ];
        Toc {
            first_track: 1,
            last_track: 10,
            starts: offsets.iter().map(|o| o - PREGAP).collect(),
            lead_out: 206535 - PREGAP,
        }
    }

    #[test]
    fn disc_id_matches_musicbrainz() {
        assert_eq!(sample().musicbrainz_id(), "Wn8eRBtfLDfM0qjYPdxrz.Zjs_U-");
    }

    #[test]
    fn toc_string_for_lookup() {
        assert!(
            sample()
                .musicbrainz_toc()
                .starts_with("1 10 206535 150 18901 ")
        );
    }

    #[test]
    fn cddb_disc_id_and_query_match_spec() {
        // cd-discid の既知の出力例:
        // 7c0b8b0b 11 150 23115 42165 60015 79512 101560 118757 136605 159492 176067 198875 2957
        let offsets = [
            150, 23115, 42165, 60015, 79512, 101560, 118757, 136605, 159492, 176067, 198875,
        ];
        let toc = Toc {
            first_track: 1,
            last_track: 11,
            starts: offsets.iter().map(|o| o - PREGAP).collect(),
            lead_out: 2957 * SECTORS_PER_SECOND - PREGAP,
        };
        assert_eq!(toc.cddb_id(), "7c0b8b0b");
        assert_eq!(
            toc.cddb_query(),
            "7c0b8b0b 11 150 23115 42165 60015 79512 101560 118757 136605 159492 176067 198875 2957"
        );
        assert_eq!(sample().cddb_id(), "830abf0a");
    }

    #[test]
    fn data_track_at_the_end_is_cut_off() {
        let entries = [
            TocEntry {
                number: 1,
                lba: 0,
                is_data: false,
            },
            TocEntry {
                number: 2,
                lba: 20_000,
                is_data: false,
            },
            TocEntry {
                number: 3,
                lba: 60_000,
                is_data: true,
            },
        ];
        let toc = Toc::from_entries(&entries, 90_000).unwrap();
        assert_eq!(toc.last_track, 2);
        assert_eq!(toc.lead_out, 60_000 - DATA_TRACK_GAP);
        assert_eq!(toc.track_range(2), Some((20_000, 48_600)));
    }
}
