//! タグの文字を、どの文字コードで書かれていても読めるようにする。
//!
//! 古いソフトや機器は、タグを UTF-8 ではなく、その国の文字コード（日本なら Shift_JIS）で書くことが多い。
//! - 生のバイト列（WAV の RIFF INFO など）は、UTF-8 として正しければ UTF-8、そうでなければ文字コードを推定して読む。
//! - Latin-1 として読まれて文字化けした文字列（ID3v1 や、ID3v2.3 の Latin-1 フレームに Shift_JIS を入れたもの）は、
//!   バイト列に戻してから読み直す。
//!
//! 文字コードの推定には chardetng（Firefox が使うもの）を使い、1曲のタグをまとめて渡して当たりやすくする。

use encoding_rs::Encoding;

/// 推定して読み直すときの候補。chardetng の推定で誤りが出たときに順に試す。
const FALLBACKS: &[&Encoding] = &[
    encoding_rs::SHIFT_JIS,
    encoding_rs::EUC_JP,
    encoding_rs::GBK,
    encoding_rs::BIG5,
    encoding_rs::EUC_KR,
    encoding_rs::WINDOWS_1252,
];

/// バイト列の文字コードを推定する。まとめて判断したいときは、複数の値をつないで渡す。
pub fn guess_encoding(bytes: &[u8]) -> &'static Encoding {
    if std::str::from_utf8(bytes).is_ok() {
        return encoding_rs::UTF_8;
    }
    let mut d = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    d.feed(bytes, true);
    let guess = d.guess(None, chardetng::Utf8Detection::Allow);
    // 短い文字列では外れることがあるので、誤りなく読めるかで確かめる。
    if guess
        .decode_without_bom_handling_and_without_replacement(bytes)
        .is_some()
    {
        return guess;
    }
    FALLBACKS
        .iter()
        .copied()
        .find(|e| {
            e.decode_without_bom_handling_and_without_replacement(bytes)
                .is_some()
        })
        .unwrap_or(encoding_rs::WINDOWS_1252)
}

/// バイト列を、指定の文字コードで読む。最後の NUL と前後の空白は取る。
pub fn decode_with(bytes: &[u8], enc: &'static Encoding) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let (s, _, _) = enc.decode(&bytes[..end]);
    s.trim().to_string()
}

/// Latin-1 として読まれた文字列なら、元のバイト列に戻す（そうでなければ None）。
fn as_latin1_bytes(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len());
    let mut high = false;
    for c in s.chars() {
        let v = c as u32;
        if v > 0xFF {
            return None;
        }
        high |= v >= 0x80;
        out.push(v as u8);
    }
    high.then_some(out)
}

/// 1曲分のタグの文字列を見て、文字化けしていれば直す。
///
/// どれか1つでも Latin-1 の範囲の文字だけでできていて、8bit の文字を含むときに、
/// それらをまとめてバイト列に戻し、文字コードを推定して読み直す。
/// 読み直した結果に、Latin-1 にない文字（日本語など）が入るときだけ置き換える。
/// 戻り値は直したかどうか。
pub fn repair_mojibake(values: &mut [&mut Option<String>]) -> bool {
    let mut joined = Vec::new();
    for v in values.iter() {
        if let Some(b) = v.as_deref().and_then(as_latin1_bytes) {
            joined.extend_from_slice(&b);
            joined.push(b' ');
        }
    }
    if joined.is_empty() {
        return false;
    }
    let enc = guess_encoding(&joined);
    if enc == encoding_rs::WINDOWS_1252 {
        return false; // 本当に西欧の文字（é など）だった
    }
    let mut changed = false;
    for v in values.iter_mut() {
        let Some(bytes) = v.as_deref().and_then(as_latin1_bytes) else {
            continue;
        };
        let fixed = decode_with(&bytes, enc);
        if fixed.chars().any(|c| c as u32 > 0xFF) || enc == encoding_rs::UTF_8 {
            **v = Some(fixed);
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sjis(s: &str) -> Vec<u8> {
        encoding_rs::SHIFT_JIS.encode(s).0.into_owned()
    }

    #[test]
    fn utf8_stays_utf8() {
        assert_eq!(
            guess_encoding("うんざり蹴ったり".as_bytes()),
            encoding_rs::UTF_8
        );
        assert_eq!(guess_encoding(b"Two Worlds Apart"), encoding_rs::UTF_8);
    }

    #[test]
    fn short_shift_jis_is_detected() {
        for s in [
            "うんざり蹴ったり",
            "アニメ",
            "86 -エイティシックス- オリジナル・サウンドトラック [Disc 2]",
        ] {
            let b = sjis(s);
            let e = guess_encoding(&b);
            assert_eq!(decode_with(&b, e), s, "{s} を {} と推定した", e.name());
        }
    }

    #[test]
    fn latin1_mojibake_is_repaired() {
        // Shift_JIS のバイト列を Latin-1 として読んだ文字列。
        let to_latin1 = |s: &str| sjis(s).iter().map(|&b| b as char).collect::<String>();
        let mut title = Some(to_latin1("君に夢中"));
        let mut artist = Some(to_latin1("宇多田ヒカル"));
        let mut plain = Some("BADモード".to_string()); // もともと正しい
        let mut none: Option<String> = None;
        assert!(repair_mojibake(&mut [
            &mut title,
            &mut artist,
            &mut plain,
            &mut none
        ]));
        assert_eq!(title.as_deref(), Some("君に夢中"));
        assert_eq!(artist.as_deref(), Some("宇多田ヒカル"));
        assert_eq!(plain.as_deref(), Some("BADモード"));
    }

    #[test]
    fn real_latin1_is_left_alone() {
        let mut a = Some("Beyoncé".to_string());
        let mut b = Some("Sigur Rós".to_string());
        assert!(!repair_mojibake(&mut [&mut a, &mut b]));
        assert_eq!(a.as_deref(), Some("Beyoncé"));
    }

    #[test]
    fn utf8_read_as_latin1_is_repaired() {
        let broken: String = "ハイレゾ".as_bytes().iter().map(|&b| b as char).collect();
        let mut v = Some(broken);
        assert!(repair_mojibake(&mut [&mut v]));
        assert_eq!(v.as_deref(), Some("ハイレゾ"));
    }
}
