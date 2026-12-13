//! 機器ごとに「そのまま送るか、変換するか、何に変換するか」を決める。
//!
//! 決まり:
//! - 原本は書き換えない。変換したものだけを機器に送る。
//! - 非可逆（MP3 / AAC / Opus / Vorbis）の曲は、機器が鳴らせるならそのまま送る。非可逆から非可逆への変換は、音が悪くなるだけなので避ける。
//! - 可逆（FLAC / ALAC / WAV / AIFF / WavPack / APE / DSD）の曲は、プリセットに従う。
//! - サンプルレートとビット深度は、機器の上限に合わせて下げる。サンプルレートは同じ系列（44.1k 系 / 48k 系）のまま下げる。
//! - DSD を鳴らせない機器には、FLAC 24bit / 176.4kHz（上限がそれより低ければその範囲で最大）にする。

use crate::library::{AudioFormat, Track};
pub use crate::retag::InfoEncoding;

/// 音声の種類（コーデック）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Codec {
    Flac,
    Mp3,
    Aac,
    Alac,
    Opus,
    Vorbis,
    Wav,
    Aiff,
    WavPack,
    Ape,
    Dsd,
}

impl Codec {
    pub fn of(format: AudioFormat) -> Self {
        match format {
            AudioFormat::Flac => Self::Flac,
            AudioFormat::Mp3 => Self::Mp3,
            AudioFormat::M4a | AudioFormat::Aac => Self::Aac,
            AudioFormat::Alac => Self::Alac,
            AudioFormat::Opus => Self::Opus,
            AudioFormat::Vorbis => Self::Vorbis,
            AudioFormat::Wav => Self::Wav,
            AudioFormat::Aiff => Self::Aiff,
            AudioFormat::WavPack => Self::WavPack,
            AudioFormat::Ape => Self::Ape,
            AudioFormat::Dsf | AudioFormat::Dff => Self::Dsd,
        }
    }

    pub fn is_lossless(self) -> bool {
        matches!(
            self,
            Self::Flac
                | Self::Alac
                | Self::Wav
                | Self::Aiff
                | Self::WavPack
                | Self::Ape
                | Self::Dsd
        )
    }
}

/// 機器が鳴らせる範囲。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capability {
    pub codecs: Vec<Codec>,
    pub max_sample_rate: u32,
    pub max_bit_depth: u8,
}

impl Capability {
    /// Android スマホ（標準のデコーダで鳴らせるもの）。
    pub fn android() -> Self {
        use Codec::*;
        Self {
            codecs: vec![Flac, Mp3, Aac, Opus, Vorbis, Wav],
            max_sample_rate: 192_000,
            max_bit_depth: 24,
        }
    }

    /// DAP（ハイレゾ FLAC まで）。
    pub fn dap() -> Self {
        use Codec::*;
        Self {
            codecs: vec![Flac, Mp3, Aac, Alac, Vorbis, Wav, Aiff],
            max_sample_rate: 192_000,
            max_bit_depth: 24,
        }
    }

    /// DAP（DSD も鳴らせる）。
    pub fn dap_dsd() -> Self {
        use Codec::*;
        Self {
            codecs: vec![Flac, Mp3, Aac, Alac, Vorbis, Wav, Aiff, WavPack, Ape, Dsd],
            max_sample_rate: 384_000,
            max_bit_depth: 32,
        }
    }

    /// 古い MP3 プレーヤー。
    pub fn mp3_player() -> Self {
        Self {
            codecs: vec![Codec::Mp3],
            max_sample_rate: 48_000,
            max_bit_depth: 16,
        }
    }

    pub fn plays(&self, c: Codec) -> bool {
        self.codecs.contains(&c)
    }
}

/// 形式のプリセット（機器ごとに選ぶ）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// 高音質・そのまま。鳴らせないものだけ変換する。
    Original,
    /// 可逆の曲を FLAC にそろえる。
    Flac,
    /// 可逆の曲を MP3 320kbps にする。
    Mp3,
    /// 可逆の曲を Opus にする（容量優先）。
    Opus { kbps: u32 },
}

impl Preset {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "original" => Self::Original,
            "flac" => Self::Flac,
            "mp3" => Self::Mp3,
            "opus" => Self::Opus { kbps: 160 },
            _ => return None,
        })
    }
}

/// 変換の中身。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encode {
    pub codec: Codec,
    /// None ならそのまま。
    pub sample_rate: Option<u32>,
    /// None ならそのまま（FLAC のみ使う）。
    pub bit_depth: Option<u8>,
    /// 非可逆のときのビットレート。
    pub bitrate_kbps: Option<u32>,
}

impl Encode {
    pub fn extension(&self) -> &'static str {
        match self.codec {
            Codec::Flac => "flac",
            Codec::Mp3 => "mp3",
            Codec::Aac => "m4a",
            Codec::Opus => "opus",
            _ => "flac",
        }
    }

    /// 変換の条件を表す短い文字列。キャッシュの鍵と、機器の記録に使う。
    pub fn tag(&self) -> String {
        let mut s = self.extension().to_string();
        if let Some(b) = self.bit_depth {
            s += &format!("-{b}bit");
        }
        if let Some(r) = self.sample_rate {
            s += &format!("-{r}hz");
        }
        if let Some(k) = self.bitrate_kbps {
            s += &format!("-{k}k");
        }
        s
    }
}

/// 1曲をどうするか。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// そのまま送る。
    Copy,
    /// 形式はそのままで、タグだけ標準の形に書き直したコピーを送る（ID3 などは UTF-8）。
    /// 文字化けや独自の項目から直して読んだ曲（`Track::tags_repaired`）に使う。
    /// 中身は、WAV の RIFF INFO をどの文字コードで書くか。
    Retag(InfoEncoding),
    /// 変換して送る。
    Encode(Encode),
}

impl Decision {
    /// 機器に置くファイルの拡張子。
    pub fn extension(&self, track: &Track) -> &'static str {
        match self {
            Self::Copy | Self::Retag(_) => track.format.extension(),
            Self::Encode(e) => e.extension(),
        }
    }

    /// 機器の記録に残す、送り方の印。
    pub fn tag(&self) -> String {
        match self {
            Self::Copy => "copy".into(),
            Self::Retag(info) => format!("copy-retag2-info-{}", info.slug()),
            // タグを直して読んだ曲は、変換するときも直したタグを渡すので、印を変える。
            Self::Encode(e) => e.tag(),
        }
    }
}

const DSD_TARGET_RATE: u32 = 176_400;

/// 上限以下で、元と同じ系列（44.1k 系 / 48k 系）の最大のサンプルレート。
fn fit_rate(rate: u32, max: u32) -> u32 {
    if rate <= max {
        return rate;
    }
    let base = if rate.is_multiple_of(44_100) {
        44_100
    } else {
        48_000
    };
    let mut r = base;
    while r * 2 <= max {
        r *= 2;
    }
    if r > max { max } else { r }
}

/// 1曲の送り方を決める。タグを直して読んだ曲で、そのまま送るはずのものは、タグを書き直して送る。
/// WAV の RIFF INFO は UTF-8 で書く（`decide_with` で変えられる）。
pub fn decide(track: &Track, preset: Preset, cap: &Capability) -> Decision {
    decide_with(track, preset, cap, InfoEncoding::default())
}

/// `decide` の、WAV の RIFF INFO の文字コードを指定できる版。
pub fn decide_with(
    track: &Track,
    preset: Preset,
    cap: &Capability,
    info: InfoEncoding,
) -> Decision {
    match decide_format(track, preset, cap) {
        Decision::Copy if track.tags_repaired => Decision::Retag(info),
        d => d,
    }
}

/// `decide_with` に、アップサンプリングを足した版。
///
/// `upsample` は、上げる先のサンプルレートの上限（例: 192000）。可逆の曲を FLAC で送るときだけ、
/// 元と同じ系列（44.1k 系 / 48k 系）で、この上限と機器の上限の両方に収まる最大のレートへ上げる。
/// ビット深度は 24 bit にする。非可逆で送る曲と、すでにそれ以上のレートの曲には何もしない。
pub fn decide_full(
    track: &Track,
    preset: Preset,
    cap: &Capability,
    info: InfoEncoding,
    upsample: Option<u32>,
) -> Decision {
    let d = decide_with(track, preset, cap, info);
    match upsample {
        Some(max) => upsample_decision(track, d, cap, max),
        None => d,
    }
}

fn upsample_decision(track: &Track, d: Decision, cap: &Capability, max: u32) -> Decision {
    let codec = Codec::of(track.format);
    // 元が非可逆なら上げても音は増えない。DSD は別の決まり（176.4kHz の FLAC）に任せる。
    if !codec.is_lossless() || codec == Codec::Dsd || !cap.plays(Codec::Flac) {
        return d;
    }
    let src_rate = track.sample_rate.unwrap_or(44_100);
    let (out_rate, out_depth) = match &d {
        Decision::Copy | Decision::Retag(_) => (src_rate, track.bit_depth.unwrap_or(16)),
        Decision::Encode(e) if e.codec == Codec::Flac => (
            e.sample_rate.unwrap_or(src_rate),
            e.bit_depth.unwrap_or(track.bit_depth.unwrap_or(16)),
        ),
        // MP3 / Opus などにする曲は上げない。
        Decision::Encode(_) => return d,
    };
    let target = family_max(src_rate, max.min(cap.max_sample_rate));
    if target <= out_rate {
        return d;
    }
    Decision::Encode(Encode {
        codec: Codec::Flac,
        sample_rate: Some(target),
        bit_depth: Some(if cap.max_bit_depth >= 24 {
            24
        } else {
            out_depth.min(16)
        }),
        bitrate_kbps: None,
    })
}

/// 元と同じ系列で、上限以下の最大のレート。上限が系列の最初より低ければ元のまま。
fn family_max(rate: u32, max: u32) -> u32 {
    let base = if rate.is_multiple_of(44_100) {
        44_100
    } else {
        48_000
    };
    if max < base {
        return rate;
    }
    let mut r = base;
    while r * 2 <= max {
        r *= 2;
    }
    r.max(rate.min(max))
}

fn decide_format(track: &Track, preset: Preset, cap: &Capability) -> Decision {
    let codec = Codec::of(track.format);
    let rate = track.sample_rate.unwrap_or(44_100);
    let depth = track.bit_depth.unwrap_or(16);
    let within_limits = rate <= cap.max_sample_rate && depth <= cap.max_bit_depth;

    // DSD のサンプルレート（2.8MHz など）は PCM の上限と比べない。
    // 鳴らせる機器にはそのまま、鳴らせない機器には PCM にした FLAC を送る。
    if codec == Codec::Dsd {
        if cap.plays(Codec::Dsd) && preset == Preset::Original {
            return Decision::Copy;
        }
        return match preset {
            Preset::Mp3 => Decision::Encode(Encode {
                codec: Codec::Mp3,
                sample_rate: Some(fit_rate(44_100, cap.max_sample_rate.min(48_000))),
                bit_depth: None,
                bitrate_kbps: Some(320),
            }),
            Preset::Opus { kbps } if cap.plays(Codec::Opus) => Decision::Encode(Encode {
                codec: Codec::Opus,
                sample_rate: None,
                bit_depth: None,
                bitrate_kbps: Some(kbps),
            }),
            _ if cap.plays(Codec::Flac) => to_flac(cap, DSD_TARGET_RATE, 24),
            _ => Decision::Encode(lossy_fallback(cap)),
        };
    }

    if !codec.is_lossless() {
        if cap.plays(codec) {
            return Decision::Copy;
        }
        // 鳴らせない非可逆の曲は、機器が鳴らせる非可逆へ。
        return Decision::Encode(lossy_fallback(cap));
    }

    let target = match preset {
        Preset::Original => {
            if cap.plays(codec) && within_limits {
                return Decision::Copy;
            }
            if cap.plays(Codec::Flac) {
                Codec::Flac
            } else {
                return Decision::Encode(lossy_fallback(cap));
            }
        }
        Preset::Flac => {
            if !cap.plays(Codec::Flac) {
                return Decision::Encode(lossy_fallback(cap));
            }
            Codec::Flac
        }
        Preset::Mp3 => {
            return Decision::Encode(Encode {
                codec: Codec::Mp3,
                sample_rate: mp3_rate(rate, cap),
                bit_depth: None,
                bitrate_kbps: Some(320),
            });
        }
        Preset::Opus { kbps } => {
            if !cap.plays(Codec::Opus) {
                return Decision::Encode(lossy_fallback(cap));
            }
            // Opus は 48kHz で動くので、サンプルレートは FFmpeg に任せる。
            return Decision::Encode(Encode {
                codec: Codec::Opus,
                sample_rate: None,
                bit_depth: None,
                bitrate_kbps: Some(kbps),
            });
        }
    };

    if target == Codec::Flac && codec == Codec::Flac && within_limits {
        return Decision::Copy;
    }
    debug_assert_eq!(target, Codec::Flac);
    to_flac(cap, rate, depth)
}

/// 機器の上限に合わせた FLAC にする。
fn to_flac(cap: &Capability, rate: u32, depth: u8) -> Decision {
    let new_rate = fit_rate(rate, cap.max_sample_rate);
    let new_depth = depth.min(cap.max_bit_depth).max(16);
    // FLAC は 16 / 24 bit で書く（32bit は 24bit に落とす）。
    let new_depth = if new_depth > 16 { 24 } else { 16 };
    Decision::Encode(Encode {
        codec: Codec::Flac,
        sample_rate: Some(new_rate),
        bit_depth: Some(new_depth),
        bitrate_kbps: None,
    })
}

/// MP3 は 48kHz までなので、それより高ければ同じ系列で下げる。
fn mp3_rate(rate: u32, cap: &Capability) -> Option<u32> {
    let r = fit_rate(rate, cap.max_sample_rate.min(48_000));
    (r != rate).then_some(r)
}

/// 機器が鳴らせる非可逆の形式。MP3 → AAC → Opus の順に探す。
fn lossy_fallback(cap: &Capability) -> Encode {
    if cap.plays(Codec::Aac) && !cap.plays(Codec::Mp3) {
        return Encode {
            codec: Codec::Aac,
            sample_rate: None,
            bit_depth: None,
            bitrate_kbps: Some(256),
        };
    }
    if cap.plays(Codec::Opus) && !cap.plays(Codec::Mp3) {
        return Encode {
            codec: Codec::Opus,
            sample_rate: None,
            bit_depth: None,
            bitrate_kbps: Some(160),
        };
    }
    Encode {
        codec: Codec::Mp3,
        sample_rate: None,
        bit_depth: None,
        bitrate_kbps: Some(320),
    }
}

/// 変換後の大きさの見積もり（バイト）。空き容量の確認に使う。
pub fn estimate_size(track: &Track, d: &Decision) -> u64 {
    let secs = track.duration_ms as f64 / 1000.0;
    match d {
        Decision::Copy | Decision::Retag(_) => track.size,
        Decision::Encode(e) => match e.bitrate_kbps {
            Some(k) => (k as f64 * 1000.0 / 8.0 * secs) as u64,
            None => {
                let rate = e.sample_rate.or(track.sample_rate).unwrap_or(44_100) as f64;
                let depth = e.bit_depth.unwrap_or(16) as f64;
                let ch = track.channels.unwrap_or(2) as f64;
                // FLAC はだいたい元の PCM の 6 割。
                let est = (rate * depth / 8.0 * ch * secs * 0.6) as u64;
                if est == 0 { track.size } else { est }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutTags;
    use std::path::PathBuf;

    fn track(format: AudioFormat, rate: u32, depth: u8) -> Track {
        Track {
            path: PathBuf::from("x"),
            rel_path: PathBuf::from("x"),
            format,
            size: 1000,
            modified: None,
            tags: LayoutTags::default(),
            duration_ms: 60_000,
            sample_rate: Some(rate),
            bit_depth: Some(depth),
            channels: Some(2),
            tag_error: None,
            extra: Default::default(),
            tags_repaired: false,
            key: None,
        }
    }

    fn flac(rate: u32, depth: u8) -> Decision {
        Decision::Encode(Encode {
            codec: Codec::Flac,
            sample_rate: Some(rate),
            bit_depth: Some(depth),
            bitrate_kbps: None,
        })
    }

    #[test]
    fn cd_flac_is_copied_to_android() {
        assert_eq!(
            decide(
                &track(AudioFormat::Flac, 44_100, 16),
                Preset::Original,
                &Capability::android()
            ),
            Decision::Copy
        );
    }

    #[test]
    fn alac_becomes_flac_on_android_but_is_copied_to_dap() {
        let t = track(AudioFormat::Alac, 96_000, 24);
        assert_eq!(
            decide(&t, Preset::Original, &Capability::android()),
            flac(96_000, 24)
        );
        assert_eq!(
            decide(&t, Preset::Original, &Capability::dap()),
            Decision::Copy
        );
    }

    #[test]
    fn dsd_becomes_24bit_176k_flac() {
        let t = track(AudioFormat::Dsf, 2_822_400, 1);
        assert_eq!(
            decide(&t, Preset::Original, &Capability::android()),
            flac(176_400, 24)
        );
        assert_eq!(
            decide(&t, Preset::Original, &Capability::dap_dsd()),
            Decision::Copy
        );
    }

    #[test]
    fn dsd_respects_lower_rate_limit() {
        let mut cap = Capability::android();
        cap.max_sample_rate = 96_000;
        assert_eq!(
            decide(
                &track(AudioFormat::Dff, 2_822_400, 1),
                Preset::Original,
                &cap
            ),
            flac(88_200, 24)
        );
    }

    #[test]
    fn thirty_two_bit_flac_drops_to_24bit() {
        assert_eq!(
            decide(
                &track(AudioFormat::Flac, 96_000, 32),
                Preset::Original,
                &Capability::android()
            ),
            flac(96_000, 24)
        );
    }

    #[test]
    fn too_high_rate_keeps_the_family() {
        assert_eq!(
            decide(
                &track(AudioFormat::Flac, 352_800, 24),
                Preset::Original,
                &Capability::android()
            ),
            flac(176_400, 24)
        );
        assert_eq!(
            decide(
                &track(AudioFormat::Flac, 384_000, 24),
                Preset::Original,
                &Capability::android()
            ),
            flac(192_000, 24)
        );
    }

    #[test]
    fn ape_and_wavpack_become_flac() {
        assert_eq!(
            decide(
                &track(AudioFormat::Ape, 44_100, 16),
                Preset::Original,
                &Capability::android()
            ),
            flac(44_100, 16)
        );
        assert_eq!(
            decide(
                &track(AudioFormat::WavPack, 48_000, 24),
                Preset::Original,
                &Capability::dap()
            ),
            flac(48_000, 24)
        );
    }

    #[test]
    fn wav_is_flac_under_flac_preset() {
        assert_eq!(
            decide(
                &track(AudioFormat::Wav, 44_100, 16),
                Preset::Original,
                &Capability::android()
            ),
            Decision::Copy
        );
        assert_eq!(
            decide(
                &track(AudioFormat::Wav, 44_100, 16),
                Preset::Flac,
                &Capability::android()
            ),
            flac(44_100, 16)
        );
    }

    #[test]
    fn lossy_is_never_re_encoded_when_playable() {
        for p in [
            Preset::Original,
            Preset::Flac,
            Preset::Mp3,
            Preset::Opus { kbps: 160 },
        ] {
            assert_eq!(
                decide(
                    &track(AudioFormat::M4a, 44_100, 16),
                    p,
                    &Capability::android()
                ),
                Decision::Copy
            );
            assert_eq!(
                decide(
                    &track(AudioFormat::Mp3, 44_100, 16),
                    p,
                    &Capability::android()
                ),
                Decision::Copy
            );
        }
    }

    #[test]
    fn mp3_player_gets_mp3() {
        let cap = Capability::mp3_player();
        let mp3 = |rate| {
            Decision::Encode(Encode {
                codec: Codec::Mp3,
                sample_rate: rate,
                bit_depth: None,
                bitrate_kbps: Some(320),
            })
        };
        assert_eq!(
            decide(
                &track(AudioFormat::Flac, 44_100, 16),
                Preset::Original,
                &cap
            ),
            mp3(None)
        );
        assert_eq!(
            decide(
                &track(AudioFormat::Opus, 48_000, 16),
                Preset::Original,
                &cap
            ),
            mp3(None)
        );
        assert_eq!(
            decide(&track(AudioFormat::Flac, 96_000, 24), Preset::Mp3, &cap),
            mp3(Some(48_000))
        );
    }

    #[test]
    fn opus_preset_encodes_lossless_only() {
        let o = Decision::Encode(Encode {
            codec: Codec::Opus,
            sample_rate: None,
            bit_depth: None,
            bitrate_kbps: Some(160),
        });
        assert_eq!(
            decide(
                &track(AudioFormat::Flac, 44_100, 16),
                Preset::Opus { kbps: 160 },
                &Capability::android()
            ),
            o
        );
    }

    #[test]
    fn repaired_tags_are_rewritten_on_copies_only() {
        let mut t = track(AudioFormat::Wav, 44_100, 16);
        t.tags_repaired = true;
        assert_eq!(
            decide(&t, Preset::Original, &Capability::android()),
            Decision::Retag(InfoEncoding::Utf8)
        );
        // 変換するときは、変換の中でタグを書くので Retag にはしない。
        assert!(matches!(
            decide(&t, Preset::Flac, &Capability::android()),
            Decision::Encode(_)
        ));
    }

    #[test]
    fn upsampling_raises_lossless_within_the_family_and_limits() {
        let cap = Capability::dap();
        // CD の FLAC → 176.4kHz / 24bit（192k を上限にしても 44.1k 系のまま）。
        assert_eq!(
            decide_full(
                &track(AudioFormat::Flac, 44_100, 16),
                Preset::Original,
                &cap,
                InfoEncoding::default(),
                Some(192_000)
            ),
            flac(176_400, 24)
        );
        // 48k 系は 192k へ。
        assert_eq!(
            decide_full(
                &track(AudioFormat::Wav, 48_000, 24),
                Preset::Flac,
                &cap,
                InfoEncoding::default(),
                Some(192_000)
            ),
            flac(192_000, 24)
        );
        // 機器の上限（Android は 192k）と、すでに高い曲。
        assert_eq!(
            decide_full(
                &track(AudioFormat::Flac, 192_000, 24),
                Preset::Original,
                &Capability::android(),
                InfoEncoding::default(),
                Some(192_000)
            ),
            Decision::Copy
        );
        // 上限が 96k なら 44.1k は 88.2k。
        assert_eq!(
            decide_full(
                &track(AudioFormat::Flac, 44_100, 16),
                Preset::Original,
                &cap,
                InfoEncoding::default(),
                Some(96_000)
            ),
            flac(88_200, 24)
        );
    }

    #[test]
    fn upsampling_leaves_lossy_and_mp3_alone() {
        let cap = Capability::dap();
        let mp3 = track(AudioFormat::Mp3, 44_100, 16);
        assert_eq!(
            decide_full(
                &mp3,
                Preset::Original,
                &cap,
                InfoEncoding::default(),
                Some(192_000)
            ),
            Decision::Copy
        );
        let d = decide_full(
            &track(AudioFormat::Flac, 44_100, 16),
            Preset::Mp3,
            &cap,
            InfoEncoding::default(),
            Some(192_000),
        );
        assert!(matches!(
            d,
            Decision::Encode(Encode {
                codec: Codec::Mp3,
                ..
            })
        ));
    }

    #[test]
    fn tags_are_stable() {
        assert_eq!(flac(176_400, 24).tag(), "flac-24bit-176400hz");
        assert_eq!(Decision::Copy.tag(), "copy");
    }

    #[test]
    fn size_estimates_are_reasonable() {
        let t = track(AudioFormat::Flac, 44_100, 16);
        let mp3 = Decision::Encode(Encode {
            codec: Codec::Mp3,
            sample_rate: None,
            bit_depth: None,
            bitrate_kbps: Some(320),
        });
        assert_eq!(estimate_size(&t, &mp3), 2_400_000); // 320kbps × 60 秒
        assert_eq!(estimate_size(&t, &Decision::Copy), 1000);
    }
}
