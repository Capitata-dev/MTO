//! MusicBrainz（https://musicbrainz.org）で CD の曲名などを調べる。キーは要らない。
//!
//! - 送るのは CD の Disc ID と目次（TOC）だけ。
//! - 決まりに従い、名前と連絡先（リポジトリの URL）を User-Agent に入れる。問い合わせは CD 1 枚につき 1 回。
//! - ジャケットは Cover Art Archive（https://coverartarchive.org）から取る。

use crate::discid::Toc;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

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
}

#[derive(Debug, Clone, Serialize)]
pub struct CdTrackInfo {
    pub number: u32,
    pub title: String,
    pub artist: String,
    pub recording_id: Option<String>,
}

#[derive(Debug)]
pub enum LookupError {
    Network(String),
    Format(String),
}

impl std::fmt::Display for LookupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LookupError::Network(e) => write!(f, "MusicBrainz につながりません: {e}"),
            LookupError::Format(e) => write!(f, "MusicBrainz の答えを読めません: {e}"),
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
    let url = format!("https://musicbrainz.org/ws/2/discid/{id}");
    let result = agent()
        .get(&url)
        .query("toc", toc.musicbrainz_toc())
        .query("inc", "artist-credits recordings release-groups")
        .query("cdstubs", "no")
        .query("fmt", "json")
        .call();
    let mut resp = match result {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(Vec::new()),
        Err(e) => return Err(LookupError::Network(e.to_string())),
    };
    let body: Value = serde_json::from_reader(resp.body_mut().as_reader())
        .map_err(|e| LookupError::Format(e.to_string()))?;
    Ok(parse(&body, &id, toc.track_count()))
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
        });
    }
    // Disc ID がそのまま合うものを先に。
    out.sort_by_key(|r| !r.exact);
    out
}

/// 表のジャケット（500px 程度）。なければ None。
pub fn front_cover(release_id: &str) -> Option<Vec<u8>> {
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
}
