//! MusicBrainz（https://musicbrainz.org）で CD の曲名などを調べる。キーは要らない。
//!
//! - 送るのは CD の Disc ID と目次（TOC）だけ。
//! - 決まりに従い、名前と連絡先（リポジトリの URL）を User-Agent に入れる。
//! - 問い合わせは、アプリ全体で 1 秒に 1 回まで（`pace`）。CD の検索、新しい曲の確認、ジャケットの検索が
//!   重なっても、順番に送る。決まりを超えると 503 で断られる。
//! - ジャケットは Cover Art Archive（https://coverartarchive.org）から取る。

use crate::discid::Toc;
use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const USER_AGENT: &str = concat!(
    "MusicTakeOut/",
    env!("CARGO_PKG_VERSION"),
    " ( https://github.com/Capitata-dev/MTO )"
);

/// 調べた結果の1枚（1つのリリースの、その CD にあたる1枚）。
#[derive(Debug, Clone, Serialize)]
pub struct CdRelease {
    pub release_id: String,
    pub title: String,
    pub artist: String,
    /// アルバムのアーティストが2人以上か（「feat.」で加わっただけの人は数えない）。
    pub multiple_artists: bool,
    pub date: Option<String>,
    pub country: Option<String>,
    pub barcode: Option<String>,
    /// 何枚目か（1 から）と、全部で何枚か。
    pub disc_number: u32,
    pub disc_total: u32,
    /// 盤ごとの題（ある場合だけ）。
    pub disc_title: Option<String>,
    pub tracks: Vec<CdTrackInfo>,
    /// Disc ID がそのまま登録されていたか（false なら長さが近い盤）。
    pub exact: bool,
    /// 並べ替え用の名前（「Sawano, Hiroyuki」の形）。`add_details` で埋める。
    pub artist_sort: Option<String>,
    pub label: Option<String>,
    pub genre: Option<String>,
    /// リリースグループの種類（Soundtrack など）。
    pub secondary_types: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CdTrackInfo {
    pub number: u32,
    pub title: String,
    pub artist: String,
    pub recording_id: Option<String>,
    /// 以下は `add_details` で埋める。
    pub artist_sort: Option<String>,
    pub composers: Vec<String>,
    pub lyricists: Vec<String>,
    pub vocalists: Vec<String>,
    pub isrc: Option<String>,
}

#[derive(Debug)]
pub enum LookupError {
    Network(String),
    Format(String),
    /// CDDB サーバーのエラー。文はそのまま見せる（MusicBrainz のせいにしない）。
    Cddb(String),
}

impl std::fmt::Display for LookupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LookupError::Network(e) => f.write_str(&crate::msg!(
                "MusicBrainz に接続できません: {e}",
                "Can’t reach MusicBrainz: {e}"
            )),
            LookupError::Format(e) => f.write_str(&crate::msg!(
                "MusicBrainz の答えを読めません: {e}",
                "Can’t read the MusicBrainz response: {e}"
            )),
            LookupError::Cddb(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for LookupError {}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_global(Some(Duration::from_secs(20)))
        // 機能は native-tls だけを入れている。既定の Rustls・WebPki のままだと https で止まる。
        // 証明書は OS のものを使う。
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

/// CD を調べる。見つからなければ空の一覧。
pub fn lookup(toc: &Toc) -> Result<Vec<CdRelease>, LookupError> {
    let id = toc.musicbrainz_id();
    let toc_text = toc.musicbrainz_toc();
    let body = request(
        &format!("https://musicbrainz.org/ws/2/discid/{id}"),
        &[
            ("toc", &toc_text),
            ("inc", "artist-credits recordings release-groups"),
            ("cdstubs", "no"),
            ("fmt", "json"),
        ],
    )?;
    Ok(body
        .map(|b| parse(&b, &id, toc.track_count()))
        .unwrap_or_default())
}

/// MusicBrainz の答え（JSON）から、この CD にあたる盤を取り出す。
pub fn parse(body: &Value, disc_id: &str, track_count: usize) -> Vec<CdRelease> {
    let releases = body["releases"].as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for r in &releases {
        let media = r["media"].as_array().cloned().unwrap_or_default();
        let has_id = |m: &Value| {
            m["discs"]
                .as_array()
                .is_some_and(|ds| ds.iter().any(|d| d["id"] == disc_id))
        };
        // Disc ID が合う盤、なければ曲数が合う最初の CD。
        let (medium, exact) = match media.iter().find(|m| has_id(m)) {
            Some(m) => (m, true),
            None => match media
                .iter()
                .find(|m| m["tracks"].as_array().map(Vec::len) == Some(track_count))
            {
                Some(m) => (m, false),
                None => continue,
            },
        };
        let album_artist = credit(&r["artist-credit"]);
        let tracks = medium["tracks"]
            .as_array()
            .map(|ts| {
                ts.iter()
                    .enumerate()
                    .map(|(i, t)| {
                        let artist = credit(&t["artist-credit"]);
                        CdTrackInfo {
                            number: t["position"]
                                .as_u64()
                                .map(|n| n as u32)
                                .unwrap_or(i as u32 + 1),
                            title: str_of(&t["title"])
                                .or_else(|| str_of(&t["recording"]["title"]))
                                .unwrap_or_default(),
                            artist: if artist.is_empty() {
                                album_artist.clone()
                            } else {
                                artist
                            },
                            recording_id: str_of(&t["recording"]["id"]),
                            artist_sort: None,
                            composers: Vec::new(),
                            lyricists: Vec::new(),
                            vocalists: Vec::new(),
                            isrc: None,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let cd_count = media
            .iter()
            .filter(|m| str_of(&m["format"]).is_none_or(|f| f.contains("CD")))
            .count()
            .max(1);
        out.push(CdRelease {
            release_id: str_of(&r["id"]).unwrap_or_default(),
            title: str_of(&r["title"]).unwrap_or_default(),
            artist: album_artist,
            multiple_artists: credit_count(&r["artist-credit"]) > 1,
            date: str_of(&r["date"]),
            country: str_of(&r["country"]),
            barcode: str_of(&r["barcode"]),
            disc_number: medium["position"].as_u64().unwrap_or(1) as u32,
            disc_total: cd_count.max(media.len()) as u32,
            disc_title: str_of(&medium["title"]),
            tracks,
            exact,
            artist_sort: None,
            label: None,
            genre: None,
            secondary_types: r["release-group"]["secondary-types"]
                .as_array()
                .map(|a| a.iter().filter_map(str_of).collect())
                .unwrap_or_default(),
        });
    }
    // Disc ID がそのまま合うものを先に。
    out.sort_by_key(|r| !r.exact);
    out
}

/// 作曲者・作詞者・ボーカル・ISRC・レーベル・ジャンル・並べ替え用の名前を足す。
/// 盤の問い合わせ（discid）ではこれらを頼めないので、リリースをもう1回問い合わせる。
pub fn add_details(r: &mut CdRelease) -> Result<(), LookupError> {
    let url = format!("https://musicbrainz.org/ws/2/release/{}", r.release_id);
    let body = get_json(
        &url,
        &[
            (
                "inc",
                "artist-credits recordings labels genres recording-level-rels work-rels work-level-rels artist-rels",
            ),
            ("fmt", "json"),
        ],
    )?;
    apply_details(r, &body);
    Ok(())
}

/// 問い合わせる。混んでいる（503）ときは少し待って3回まで試す。
fn get_json(url: &str, query: &[(&str, &str)]) -> Result<Value, LookupError> {
    request(url, query)?.ok_or_else(|| {
        LookupError::Network(crate::msg!("見つかりません（404）", "Not found (404)"))
    })
}

/// MusicBrainz の決まり（1 秒に 1 回まで）を守るための間隔。少し余裕をみる。
const PACE: Duration = Duration::from_millis(1100);
/// 最後に問い合わせた時刻。アプリのどのスレッドからの問い合わせも、ここで順番を待つ。
static LAST_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);

/// 前の問い合わせから `PACE` たつまで待つ。待つあいだは次の問い合わせも並んで待つ。
fn pace() {
    let mut last = LAST_REQUEST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = *last {
        let left = PACE.saturating_sub(t.elapsed());
        if !left.is_zero() {
            std::thread::sleep(left);
        }
    }
    *last = Some(Instant::now());
}

/// 1 回の問い合わせ。見つからない（404）ときは `None`。混んでいる（503）ときは、間をのばして 5 回まで試す。
fn request(url: &str, query: &[(&str, &str)]) -> Result<Option<Value>, LookupError> {
    let mut wait = Duration::from_secs(2);
    for attempt in 0..5 {
        pace();
        let mut req = agent().get(url);
        for (k, v) in query {
            req = req.query(*k, *v);
        }
        match req.call() {
            Ok(mut resp) => {
                return serde_json::from_reader(resp.body_mut().as_reader())
                    .map(Some)
                    .map_err(|e| LookupError::Format(e.to_string()));
            }
            Err(ureq::Error::StatusCode(404)) => return Ok(None),
            Err(ureq::Error::StatusCode(503)) if attempt < 4 => {
                std::thread::sleep(wait);
                wait = (wait * 2).min(Duration::from_secs(8));
            }
            Err(ureq::Error::StatusCode(503)) => break,
            Err(e) => return Err(LookupError::Network(e.to_string())),
        }
    }
    Err(LookupError::Network(crate::msg!(
        "MusicBrainz が混んでいます",
        "MusicBrainz is busy"
    )))
}

/// リリースの答えから、詳しい情報を写す。
pub fn apply_details(r: &mut CdRelease, body: &Value) {
    r.artist_sort = sort_credit(&body["artist-credit"]);
    r.label = body["label-info"]
        .as_array()
        .and_then(|ls| ls.iter().find_map(|l| str_of(&l["label"]["name"])));
    r.genre = top_genre(&body["genres"]).or_else(|| {
        r.secondary_types
            .iter()
            .any(|t| t == "Soundtrack")
            .then(|| "Soundtrack".to_string())
    });
    let Some(medium) = body["media"].as_array().and_then(|ms| {
        ms.iter()
            .find(|m| m["position"].as_u64() == Some(r.disc_number as u64))
    }) else {
        return;
    };
    let Some(tracks) = medium["tracks"].as_array() else {
        return;
    };
    for t in tracks {
        let Some(n) = t["position"].as_u64() else {
            continue;
        };
        let Some(info) = r.tracks.iter_mut().find(|x| x.number as u64 == n) else {
            continue;
        };
        let rec = &t["recording"];
        info.artist_sort = sort_credit(&t["artist-credit"]).or_else(|| r.artist_sort.clone());
        info.isrc = rec["isrcs"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(str_of);
        let rels = rec["relations"].as_array().cloned().unwrap_or_default();
        info.vocalists = names(&rels, &["vocal"]);
        for w in rels.iter().filter(|x| x["work"].is_object()) {
            let wrels = w["work"]["relations"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            push_new(&mut info.composers, names(&wrels, &["composer", "writer"]));
            push_new(&mut info.lyricists, names(&wrels, &["lyricist", "writer"]));
        }
        // 歌った人が曲のクレジットにいなければ「feat.」で足す。
        let missing: Vec<String> = info
            .vocalists
            .iter()
            .filter(|v| !info.artist.contains(v.as_str()))
            .cloned()
            .collect();
        if !missing.is_empty() {
            info.artist = format!("{} feat. {}", info.artist, missing.join(", "));
        }
    }
}

/// 関係の一覧から、その種類の人の名前を重ねずに取り出す。
fn names(rels: &[Value], types: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for x in rels {
        if types.iter().any(|t| x["type"] == *t)
            && let Some(n) = str_of(&x["artist"]["name"])
            && !out.contains(&n)
        {
            out.push(n);
        }
    }
    out
}

fn push_new(to: &mut Vec<String>, from: Vec<String>) {
    for n in from {
        if !to.contains(&n) {
            to.push(n);
        }
    }
}

/// 並べ替え用の名前。連名は「 / 」でつなぐ。
fn sort_credit(v: &Value) -> Option<String> {
    let parts: Vec<String> = v
        .as_array()?
        .iter()
        .filter_map(|p| str_of(&p["artist"]["sort-name"]))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" / "))
}

/// 票のいちばん多いジャンル。
fn top_genre(v: &Value) -> Option<String> {
    v.as_array()?
        .iter()
        .max_by_key(|g| g["count"].as_u64().unwrap_or(0))
        .and_then(|g| str_of(&g["name"]))
}

/// 曲名などで探したアルバムの候補（増えた曲の確認・アルバムの情報）。
#[derive(Debug, Clone, Serialize)]
pub struct AlbumCandidate {
    pub release_id: String,
    pub title: String,
    pub artist: String,
    pub date: Option<String>,
    pub country: Option<String>,
    pub track_count: u32,
    pub tracks: Vec<CandidateTrack>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CandidateTrack {
    pub disc: u32,
    pub number: u32,
    pub title: String,
    pub artist: String,
    pub length_ms: Option<u64>,
}

/// Lucene の検索語の中で、引用符と \ を逃がす。
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// アルバム名（とアーティスト名）でリリースを探す。曲数 `tracks` が合うものを先に並べ、
/// 上から `detail` 件だけ曲の一覧（題と長さ）も問い合わせる。問い合わせの間は 1 秒あける。
pub fn search_albums(
    album: &str,
    artist: Option<&str>,
    tracks: Option<usize>,
    detail: usize,
) -> Result<Vec<AlbumCandidate>, LookupError> {
    let mut q = format!("release:{}", quote(album.trim()));
    if let Some(a) = artist.map(str::trim).filter(|a| !a.is_empty()) {
        q += &format!(" AND artist:{}", quote(a));
    }
    let body = get_json(
        "https://musicbrainz.org/ws/2/release",
        &[("query", &q), ("fmt", "json"), ("limit", "15")],
    )?;
    let mut out: Vec<AlbumCandidate> = body["releases"]
        .as_array()
        .map(|rs| {
            rs.iter()
                .filter_map(|r| {
                    Some(AlbumCandidate {
                        release_id: str_of(&r["id"])?,
                        title: str_of(&r["title"]).unwrap_or_default(),
                        artist: credit(&r["artist-credit"]),
                        date: str_of(&r["date"]),
                        country: str_of(&r["country"]),
                        track_count: r["track-count"].as_u64().unwrap_or(0) as u32,
                        tracks: Vec::new(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(n) = tracks {
        // 曲数が合うものを先に。並びは MusicBrainz の点数のまま。
        out.sort_by_key(|c| c.track_count as usize != n);
    }
    for c in out.iter_mut().take(detail) {
        if let Ok(b) = get_json(
            &format!("https://musicbrainz.org/ws/2/release/{}", c.release_id),
            &[("inc", "recordings artist-credits"), ("fmt", "json")],
        ) {
            c.tracks = candidate_tracks(&b);
        }
    }
    Ok(out)
}

/// 1つのリリースを、候補の形で読む（曲の一覧つき）。
pub fn release_candidate(release_id: &str) -> Result<AlbumCandidate, LookupError> {
    let b = get_json(
        &format!("https://musicbrainz.org/ws/2/release/{release_id}"),
        &[("inc", "recordings artist-credits"), ("fmt", "json")],
    )?;
    let tracks = candidate_tracks(&b);
    Ok(AlbumCandidate {
        release_id: release_id.to_string(),
        title: str_of(&b["title"]).unwrap_or_default(),
        artist: credit(&b["artist-credit"]),
        date: str_of(&b["date"]),
        country: str_of(&b["country"]),
        track_count: tracks.len() as u32,
        tracks,
    })
}

fn candidate_tracks(body: &Value) -> Vec<CandidateTrack> {
    let mut out = Vec::new();
    for m in body["media"].as_array().into_iter().flatten() {
        let disc = m["position"].as_u64().unwrap_or(1) as u32;
        for t in m["tracks"].as_array().into_iter().flatten() {
            out.push(CandidateTrack {
                disc,
                number: t["position"].as_u64().unwrap_or(0) as u32,
                title: str_of(&t["title"]).unwrap_or_default(),
                artist: credit(&t["artist-credit"]),
                length_ms: t["length"].as_u64(),
            });
        }
    }
    out
}

/// リリースを1つ問い合わせ、この CD（Disc ID・曲数）にあたる盤として読む（CD の「検索…」）。
pub fn release_for_disc(
    release_id: &str,
    disc_id: &str,
    track_count: usize,
) -> Result<Option<CdRelease>, LookupError> {
    let body = get_json(
        &format!("https://musicbrainz.org/ws/2/release/{release_id}"),
        &[
            ("inc", "artist-credits recordings release-groups discids"),
            ("fmt", "json"),
        ],
    )?;
    Ok(parse(
        &serde_json::json!({ "releases": [body] }),
        disc_id,
        track_count,
    )
    .into_iter()
    .next())
}

/// 小さなジャケット（250px 程度）。候補の一覧に出す。
pub fn small_cover(release_id: &str) -> Option<Vec<u8>> {
    if release_id.is_empty() || crate::cddb::is_cddb_id(release_id) {
        return None;
    }
    let url = format!("https://coverartarchive.org/release/{release_id}/front-250");
    let mut resp = agent().get(&url).call().ok()?;
    resp.body_mut()
        .with_config()
        .limit(5 * 1024 * 1024)
        .read_to_vec()
        .ok()
}

/// 表のジャケット（500px 程度）。なければ None。
pub fn front_cover(release_id: &str) -> Option<Vec<u8>> {
    if release_id.is_empty() || crate::cddb::is_cddb_id(release_id) {
        return None;
    }
    let url = format!("https://coverartarchive.org/release/{release_id}/front-500");
    let mut resp = agent().get(&url).call().ok()?;
    resp.body_mut()
        .with_config()
        .limit(20 * 1024 * 1024)
        .read_to_vec()
        .ok()
}

fn str_of(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// 「A feat. B」のような、名義のつながりを1つの文字列にする。
/// 名を連ねた人の数。「feat.」のあとの人は数えない。
fn credit_count(v: &Value) -> usize {
    let Some(parts) = v.as_array() else {
        return 0;
    };
    let mut n = 0;
    for p in parts {
        n += 1;
        let join = p["joinphrase"].as_str().unwrap_or_default().to_lowercase();
        if join.contains("feat") || join.contains("ft.") || join.contains("with") {
            break;
        }
    }
    n
}

fn credit(v: &Value) -> String {
    v.as_array()
        .map(|parts| {
            parts
                .iter()
                .map(|p| {
                    format!(
                        "{}{}",
                        p["name"].as_str().unwrap_or_default(),
                        p["joinphrase"].as_str().unwrap_or_default()
                    )
                })
                .collect::<String>()
        })
        .unwrap_or_default()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_medium_with_the_disc_id() {
        let body = serde_json::json!({
            "releases": [{
                "id": "rel-1",
                "title": "アルバム",
                "date": "2001-02-03",
                "artist-credit": [{"name": "A", "joinphrase": " feat. "}, {"name": "B"}],
                "media": [
                    {"position": 1, "format": "CD", "discs": [{"id": "other"}], "tracks": []},
                    {"position": 2, "format": "CD", "title": "Disc 2", "discs": [{"id": "XYZ"}], "tracks": [
                        {"position": 1, "title": "一曲目", "recording": {"id": "rec-1", "title": "一曲目"}},
                        {"position": 2, "title": "二曲目", "artist-credit": [{"name": "C"}], "recording": {"id": "rec-2"}}
                    ]}
                ]
            }]
        });
        let r = &parse(&body, "XYZ", 2)[0];
        assert!(r.exact);
        assert_eq!(r.artist, "A feat. B");
        assert!(!r.multiple_artists);
        assert_eq!((r.disc_number, r.disc_total), (2, 2));
        assert_eq!(r.tracks[0].artist, "A feat. B");
        assert_eq!(r.tracks[1].artist, "C");
        assert_eq!(r.tracks[1].recording_id.as_deref(), Some("rec-2"));
    }

    #[test]
    fn counts_joint_artists_but_not_featured_ones() {
        let joint = serde_json::json!([{"name": "A", "joinphrase": " / "}, {"name": "B"}]);
        let feat = serde_json::json!([{"name": "A", "joinphrase": " feat. "}, {"name": "B"}]);
        let one = serde_json::json!([{"name": "A"}]);
        assert_eq!(credit_count(&joint), 2);
        assert_eq!(credit_count(&feat), 1);
        assert_eq!(credit_count(&one), 1);
    }

    #[test]
    fn details_add_composer_vocal_and_sort_names() {
        let lookup = serde_json::json!({"releases": [{
            "id": "rel", "title": "OST",
            "artist-credit": [{"name": "A", "joinphrase": " / "}, {"name": "B"}],
            "release-group": {"secondary-types": ["Soundtrack"]},
            "media": [{"position": 1, "format": "CD", "discs": [{"id": "disc"}], "tracks": [
                {"position": 1, "title": "Song", "artist-credit": [{"name": "B"}], "recording": {"id": "r1"}}
            ]}]
        }]});
        let mut r = parse(&lookup, "disc", 1).remove(0);
        let details = serde_json::json!({
            "artist-credit": [{"artist": {"sort-name": "A, a"}}, {"artist": {"sort-name": "B, b"}}],
            "label-info": [{"label": {"name": "Label"}}],
            "genres": [],
            "media": [{"position": 1, "tracks": [{
                "position": 1,
                "artist-credit": [{"artist": {"sort-name": "B, b"}}],
                "recording": {
                    "isrcs": ["JP0000000001"],
                    "relations": [
                        {"type": "vocal", "artist": {"name": "V"}},
                        {"type": "performance", "work": {"relations": [
                            {"type": "composer", "artist": {"name": "B"}},
                            {"type": "lyricist", "artist": {"name": "L1"}},
                            {"type": "lyricist", "artist": {"name": "L2"}}
                        ]}}
                    ]
                }
            }]}]
        });
        apply_details(&mut r, &details);
        let t = &r.tracks[0];
        assert_eq!(t.artist, "B feat. V");
        assert_eq!(t.composers, ["B"]);
        assert_eq!(t.lyricists, ["L1", "L2"]);
        assert_eq!(t.isrc.as_deref(), Some("JP0000000001"));
        assert_eq!(t.artist_sort.as_deref(), Some("B, b"));
        assert_eq!(r.artist_sort.as_deref(), Some("A, a / B, b"));
        assert_eq!(r.label.as_deref(), Some("Label"));
        assert_eq!(r.genre.as_deref(), Some("Soundtrack"));
    }
}
