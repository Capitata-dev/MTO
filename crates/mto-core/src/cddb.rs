//! CDDB（freedb 互換の `cddb.cgi`）で CD の曲名を調べる。
//!
//! - 既定では使わない。利用者が設定でサーバーの URL を指定したときだけ問い合わせる。
//! - 送るのは CDDB の Disc ID、各曲の開始フレーム、全体の秒数と、固定の挨拶（`anonymous localhost`）だけ。
//! - 答えの文字コードは UTF-8（`proto=6`）と Shift_JIS などの両方に対応し、バイト列から推定して読む。

use crate::discid::Toc;
use crate::musicbrainz::{AlbumCandidate, CandidateTrack, CdRelease, CdTrackInfo, LookupError};
use crate::tagtext;
use std::time::Duration;

/// MusicBrainz のリリース ID（UUID）と区別するための頭印。
/// これの付いた ID はファイルの `MUSICBRAINZ_ALBUMID` タグには書かず、Cover Art Archive にも送らない。
pub const ID_PREFIX: &str = "cddb:";

/// 一度に詳細（`cddb read`）を取りに行く候補の上限。
const MAX_READS: usize = 5;

const USER_AGENT: &str = concat!(
    "MusicTakeOut/",
    env!("CARGO_PKG_VERSION"),
    " ( https://github.com/Capitata-dev/MTO )"
);

const HELLO: &str = concat!(
    "anonymous+localhost+MusicTakeOut+",
    env!("CARGO_PKG_VERSION")
);

pub fn is_cddb_id(release_id: &str) -> bool {
    release_id.starts_with(ID_PREFIX)
}

/// 設定された URL を整える。空欄なら `Ok(None)`、`http://`・`https://` でなければエラー。
pub fn normalize_url(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let rest = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .ok_or_else(|| {
            crate::msg!(
                "http:// または https:// で始まる URL を指定してください",
                "Enter a URL starting with http:// or https://"
            )
        })?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || host.chars().any(char::is_whitespace) {
        return Err(crate::msg!(
            "CDDB サーバーの URL が正しくありません",
            "Invalid CDDB server URL"
        ));
    }
    Ok(Some(trimmed.to_string()))
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        // 個人運営のサーバーが一時的に応答しないときも長く待たせない。登録のないアプリへの
        // 断りを 10 秒ほど遅らせて返すサーバー（gnudb）があるので、それは受け取れる長さにする。
        .timeout_global(Some(Duration::from_secs(15)))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

/// `cddb.cgi` に 1 回問い合わせて、文字コードを判別した本文を返す。
/// 古い CGI が `%20` ではなく `+` 区切りを前提にしているため、クエリ文字列をそのまま組み立てる。
/// `proto=6` を受け付けないサーバー（500 / 501）には `proto=5` で一度だけやり直す。
fn cgi_call(server_url: &str, cmd_plus: &str) -> Result<String, LookupError> {
    let base = normalize_url(server_url)
        .map_err(LookupError::Cddb)?
        .ok_or_else(|| {
            LookupError::Cddb(crate::msg!(
                "CDDB サーバーの URL が空です",
                "CDDB server URL is empty"
            ))
        })?;
    let sep = if base.contains('?') { '&' } else { '?' };
    for proto in [6u8, 5u8] {
        let url = format!("{base}{sep}cmd={cmd_plus}&hello={HELLO}&proto={proto}");
        let mut resp = agent()
            .get(&url)
            .call()
            .map_err(|e| cddb_net_err(&e.to_string()))?;
        let bytes = resp
            .body_mut()
            .with_config()
            .limit(2 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| cddb_net_err(&e.to_string()))?;
        let enc = tagtext::guess_encoding(&bytes);
        let text = tagtext::decode_with(&bytes, enc);
        let code = status_code(&text);
        if proto == 6 && matches!(code, Some(500 | 501)) {
            continue;
        }
        return Ok(text);
    }
    Err(cddb_fmt_err("Unsupported protocol level"))
}

fn cddb_net_err(detail: &str) -> LookupError {
    LookupError::Cddb(crate::msg!(
        "CDDB サーバーに接続できません: {detail}",
        "Can’t reach the CDDB server: {detail}"
    ))
}

fn cddb_fmt_err(detail: &str) -> LookupError {
    LookupError::Cddb(crate::msg!(
        "CDDB サーバーの答えを読めません: {detail}",
        "Can’t read the CDDB server response: {detail}"
    ))
}

/// サーバーがこのアプリを受け付けないという返事か。gnudb は、エラーの番号ではなく
/// `210` の一覧の 1 件（`data da117216 500 Unknown application / developer email …`）として返す。
fn refusal(line: &str) -> Option<LookupError> {
    line.to_ascii_lowercase()
        .contains("unknown application")
        .then(|| {
            LookupError::Cddb(crate::msg!(
                "この CDDB サーバーは、登録されていないアプリを受け付けません",
                "This CDDB server doesn’t accept apps that aren’t registered with it"
            ))
        })
}

fn status_code(text: &str) -> Option<u16> {
    text.lines().next()?.get(..3)?.parse().ok()
}

/// `cddb query` の 1 件分の見出し。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryMatch {
    pub category: String,
    pub disc_id: String,
    pub exact: bool,
}

/// CD を CDDB サーバーで調べる。見つからなければ空の一覧。
pub fn lookup(toc: &Toc, server_url: &str) -> Result<Vec<CdRelease>, LookupError> {
    let query_cmd = format!("cddb+query+{}", toc.cddb_query().replace(' ', "+"));
    let body = cgi_call(server_url, &query_cmd)?;
    let mut matches = parse_query(&body)?;
    matches.sort_by_key(|m| !m.exact);

    let mut out = Vec::new();
    let mut failed = None;
    for m in matches.into_iter().take(MAX_READS) {
        if !valid_token(&m.category) || !valid_token(&m.disc_id) {
            continue;
        }
        let read_cmd = format!("cddb+read+{}+{}", m.category, m.disc_id);
        let xmcd = match cgi_call(server_url, &read_cmd) {
            Ok(x) => x,
            Err(e) => {
                failed = Some(e);
                continue;
            }
        };
        if let Ok(release) = parse_xmcd(&xmcd, &m.category, &m.disc_id, m.exact)
            && release.tracks.len() == toc.track_count()
        {
            out.push(release);
        }
    }
    // 該当はあるのに 1 件も読めなかったときは、「見つからない」と区別する。
    match failed {
        Some(e) if out.is_empty() => Err(e),
        _ => Ok(out),
    }
}

/// `cddb:<category>/<discid>` の候補を 1 件読み直す（「増えた曲の確認」「照合」の適用時）。
pub fn release_candidate(
    server_url: &str,
    release_id: &str,
) -> Result<AlbumCandidate, LookupError> {
    let rest = release_id
        .strip_prefix(ID_PREFIX)
        .ok_or_else(|| cddb_fmt_err(release_id))?;
    let (category, disc_id) = rest
        .split_once('/')
        .filter(|(c, d)| valid_token(c) && valid_token(d))
        .ok_or_else(|| cddb_fmt_err(release_id))?;
    let read_cmd = format!("cddb+read+{category}+{disc_id}");
    let xmcd = cgi_call(server_url, &read_cmd)?;
    let r = parse_xmcd(&xmcd, category, disc_id, true)?;
    Ok(AlbumCandidate {
        release_id: r.release_id,
        title: r.title,
        artist: r.artist,
        date: r.date,
        country: r.country,
        track_count: r.tracks.len() as u32,
        tracks: r
            .tracks
            .into_iter()
            .map(|t| CandidateTrack {
                disc: r.disc_number,
                number: t.number,
                title: t.title,
                artist: t.artist,
                length_ms: None,
            })
            .collect(),
    })
}

fn valid_token(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `cddb query` の応答を解釈する。
pub fn parse_query(text: &str) -> Result<Vec<QueryMatch>, LookupError> {
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r'));
    let Some(head) = lines.next() else {
        return Err(cddb_fmt_err("empty response"));
    };
    let code = head
        .get(..3)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| cddb_fmt_err(head))?;
    if let Some(e) = text.lines().find_map(refusal) {
        return Err(e);
    }
    match code {
        // 200 <category> <discid> <dtitle>
        200 => {
            let rest = head.get(4..).unwrap_or_default();
            let mut parts = rest.split_whitespace();
            let (Some(cat), Some(id)) = (parts.next(), parts.next()) else {
                return Err(cddb_fmt_err(head));
            };
            Ok(vec![QueryMatch {
                category: cat.to_string(),
                disc_id: id.to_string(),
                exact: true,
            }])
        }
        // 210: 複数の完全一致、211: 近い長さの候補（`.` の行まで続く）
        210 | 211 => {
            let exact = code == 210;
            let mut out = Vec::new();
            for line in lines {
                let trimmed = line.trim();
                if trimmed == "." {
                    break;
                }
                if trimmed.is_empty() {
                    continue;
                }
                let mut parts = trimmed.split_whitespace();
                if let (Some(cat), Some(id)) = (parts.next(), parts.next()) {
                    out.push(QueryMatch {
                        category: cat.to_string(),
                        disc_id: id.to_string(),
                        exact,
                    });
                }
            }
            Ok(out)
        }
        // 202: 該当なし
        202 => Ok(Vec::new()),
        _ => Err(cddb_net_err(head)),
    }
}

/// `cddb read` の応答（XMCD 形式）を `CdRelease` に変換する。
pub fn parse_xmcd(
    text: &str,
    category: &str,
    disc_id: &str,
    exact: bool,
) -> Result<CdRelease, LookupError> {
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r'));
    let Some(head) = lines.next() else {
        return Err(cddb_fmt_err("empty response"));
    };
    let code = head.get(..3).and_then(|s| s.parse::<u16>().ok());
    if code != Some(210) {
        return Err(cddb_fmt_err(head));
    }

    let mut dtitle = String::new();
    let mut dyear = String::new();
    let mut dgenre = String::new();
    let mut ttitles: Vec<String> = Vec::new();

    for line in lines {
        if line.trim() == "." {
            break;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((raw_key, raw_val)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        // XMCD では長い値が複数行に分かれるため、前後の空白を削らずに連結してから最後に整える。
        let val = unescape_xmcd(raw_val);
        match key {
            "DTITLE" => dtitle.push_str(&val),
            "DYEAR" => dyear.push_str(&val),
            "DGENRE" => dgenre.push_str(&val),
            _ if key.starts_with("TTITLE") => {
                if let Ok(idx) = key["TTITLE".len()..].parse::<usize>()
                    && idx < 99
                {
                    if ttitles.len() <= idx {
                        ttitles.resize_with(idx + 1, String::new);
                    }
                    ttitles[idx].push_str(&val);
                }
            }
            _ => {}
        }
    }

    let dtitle = dtitle.trim();
    let (raw_artist, raw_album) = match dtitle.split_once(" / ") {
        Some((a, b)) => (a.trim(), b.trim()),
        None => (dtitle, dtitle),
    };
    if raw_album.is_empty() || raw_artist.is_empty() {
        return Err(cddb_fmt_err("no DTITLE"));
    }
    let is_various = is_various_artist(raw_artist);
    let album_artist = if is_various {
        crate::layout::VARIOUS_ARTISTS.to_string()
    } else {
        raw_artist.to_string()
    };

    // コンピレーション盤、または全曲に「 / 」が入っている盤では、曲ごとの「アーティスト / 曲名」を分ける。
    let all_have_slash = !ttitles.is_empty() && ttitles.iter().all(|t| t.contains(" / "));
    let split_tracks = is_various || all_have_slash;

    let mut distinct_artists = std::collections::HashSet::new();
    let tracks: Vec<CdTrackInfo> = ttitles
        .into_iter()
        .enumerate()
        .map(|(i, raw)| {
            let trimmed = raw.trim();
            let (artist, title) = if split_tracks
                && let Some((ta, tt)) = trimmed.split_once(" / ")
                && !ta.trim().is_empty()
                && !tt.trim().is_empty()
            {
                (ta.trim().to_string(), tt.trim().to_string())
            } else {
                (album_artist.clone(), trimmed.to_string())
            };
            // 曲名が空のまま登録されていることがある。
            let title = if title.is_empty() {
                format!("Track {:02}", i + 1)
            } else {
                title
            };
            distinct_artists.insert(artist.clone());
            CdTrackInfo {
                number: i as u32 + 1,
                title,
                artist,
                recording_id: None,
                artist_sort: None,
                composers: Vec::new(),
                lyricists: Vec::new(),
                vocalists: Vec::new(),
                isrc: None,
            }
        })
        .collect();

    let date = {
        let y = dyear.trim();
        (!y.is_empty() && y != "0" && y.chars().all(|c| c.is_ascii_digit() || c == '-'))
            .then(|| y.to_string())
    };
    let genre = {
        let g = dgenre.trim();
        (!g.is_empty()).then(|| g.to_string())
    };

    Ok(CdRelease {
        release_id: format!("{ID_PREFIX}{category}/{disc_id}"),
        title: raw_album.to_string(),
        artist: album_artist,
        multiple_artists: is_various || distinct_artists.len() > 1,
        date,
        country: None,
        barcode: None,
        disc_number: 1,
        disc_total: 1,
        disc_title: None,
        tracks,
        exact,
        artist_sort: None,
        label: None,
        genre,
        secondary_types: Vec::new(),
    })
}

fn is_various_artist(s: &str) -> bool {
    let lower = s.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "various" | "various artists" | "v.a." | "va"
    ) || s.trim() == "ヴァリアス"
        || s.trim() == "オムニバス"
}

fn unescape_xmcd(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('t') => out.push(' '),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_server_urls() {
        assert_eq!(normalize_url("   ").unwrap(), None);
        assert_eq!(
            normalize_url(" http://example.invalid:80/~cddb/cddb.cgi ").unwrap(),
            Some("http://example.invalid:80/~cddb/cddb.cgi".to_string())
        );
        assert!(normalize_url("ftp://example.invalid/cddb.cgi").is_err());
        assert!(normalize_url("http://").is_err());
    }

    #[test]
    fn parses_query_responses() {
        let single = "200 anime 830abf0a Hikari / 夜明けの手前\r\n";
        assert_eq!(
            parse_query(single).unwrap(),
            vec![QueryMatch {
                category: "anime".into(),
                disc_id: "830abf0a".into(),
                exact: true,
            }]
        );

        let multi = "210 Found exact matches, list follows\r\njpop 830abf0a A / B\r\nmisc 830abf0b C / D\r\n.\r\n";
        let m = parse_query(multi).unwrap();
        assert_eq!(m.len(), 2);
        assert!(m[0].exact && m[1].exact);
        assert_eq!(m[0].category, "jpop");
        assert_eq!(m[1].disc_id, "830abf0b");

        let inexact = "211 Found inexact matches\nrock 11223344 X / Y\n.\n";
        let m2 = parse_query(inexact).unwrap();
        assert_eq!(m2.len(), 1);
        assert!(!m2[0].exact);

        assert!(parse_query("202 No match found\r\n").unwrap().is_empty());
    }

    #[test]
    fn parses_multiline_and_compilation_xmcd() {
        let xmcd = "\
210 misc 830abf02 CD database entry follows\r\n\
# xmcd\r\n\
DISCID=830abf02\r\n\
DTITLE=Various / アニメ主題歌集 \r\n\
DTITLE=Vol.1\r\n\
DYEAR=2024\r\n\
DGENRE=Anime\r\n\
TTITLE0=歌手A / はじまりの\r\n\
TTITLE0=音\r\n\
TTITLE1=歌手B / 夜の手紙\r\n\
EXTD=\r\n\
PLAYORDER=\r\n\
.\r\n";
        let r = parse_xmcd(xmcd, "misc", "830abf02", true).unwrap();
        assert_eq!(r.release_id, "cddb:misc/830abf02");
        assert!(is_cddb_id(&r.release_id));
        assert_eq!(r.title, "アニメ主題歌集 Vol.1");
        assert_eq!(r.artist, "Various Artists");
        assert!(r.multiple_artists);
        assert_eq!(r.date.as_deref(), Some("2024"));
        assert_eq!(r.genre.as_deref(), Some("Anime"));
        assert_eq!(r.tracks.len(), 2);
        assert_eq!(r.tracks[0].artist, "歌手A");
        assert_eq!(r.tracks[0].title, "はじまりの音");
        assert_eq!(r.tracks[1].artist, "歌手B");
        assert_eq!(r.tracks[1].title, "夜の手紙");
    }

    #[test]
    fn a_refusal_is_an_error_not_an_album() {
        let r = "210 Found exact matches, list follows (until terminating `.')\r\n\
data da117216 500 Unknown application / developer email for MusicTakeOut 0.1.4\r\n.\r\n";
        let e = parse_query(r).unwrap_err().to_string();
        assert!(e.contains("CDDB") && !e.contains("MusicBrainz"), "{e}");
    }

    #[test]
    fn blank_titles_get_a_number_and_blank_albums_are_refused() {
        let r = parse_xmcd(
            "210 x\nDTITLE=A / B\nTTITLE0=\nTTITLE1=C\n.\n",
            "misc",
            "0",
            true,
        )
        .unwrap();
        assert_eq!(r.tracks[0].title, "Track 01");
        assert_eq!(r.tracks[1].title, "C");
        assert!(parse_xmcd("210 x\nDTITLE=\nTTITLE0=C\n.\n", "misc", "0", true).is_err());
    }

    #[test]
    fn lookup_handles_shift_jis_and_proto_fallback_over_http() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        // proto=6 には 501 を返し、proto=5 で Shift_JIS の応答を返す模擬サーバー（query と read で計 4 回）。
        let server = std::thread::spawn(move || {
            for _ in 0..4 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut rdr = BufReader::new(&stream);
                let mut line = String::new();
                rdr.read_line(&mut line).unwrap();
                loop {
                    let mut h = String::new();
                    if rdr.read_line(&mut h).unwrap() == 0 || h == "\r\n" {
                        break;
                    }
                }
                let body: Vec<u8> = if line.contains("proto=6") {
                    b"501 Illegal protocol level\r\n".to_vec()
                } else if line.contains("cmd=cddb+query+") {
                    encoding_rs::SHIFT_JIS
                        .encode("200 misc 12003c02 宇多田ヒカル / 初恋\r\n")
                        .0
                        .into_owned()
                } else {
                    let xmcd = "\
210 misc 12003c02 OK\r\n\
# xmcd\r\n\
DTITLE=宇多田ヒカル / 初恋\r\n\
DYEAR=2018\r\n\
DGENRE=JPop\r\n\
TTITLE0=Play A Love Song\r\n\
TTITLE1=あなた\r\n\
.\r\n";
                    encoding_rs::SHIFT_JIS.encode(xmcd).0.into_owned()
                };
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(header.as_bytes()).unwrap();
                stream.write_all(&body).unwrap();
            }
        });

        let toc = Toc {
            first_track: 1,
            last_track: 2,
            starts: vec![0, 2250],
            lead_out: 4500,
        };
        let url = format!("http://{addr}/~cddb/cddb.cgi");
        let found = lookup(&toc, &url).unwrap();
        server.join().unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].artist, "宇多田ヒカル");
        assert_eq!(found[0].title, "初恋");
        assert_eq!(found[0].tracks[1].title, "あなた");
        assert_eq!(found[0].date.as_deref(), Some("2018"));
    }
}
