//! プレイリスト（自分で作るものと、自動プレイリスト）と、再生の記録。
//!
//! PC 側の `playlists.json`（設定ファイルと同じフォルダ）に置く。曲は id（ライブラリからの相対パス、
//! `/` 区切り。`browse::track_id`）で持つので、ライブラリを読み直しても同じ曲を指す。
//!
//! 自動プレイリストの選び方（キャンバスの「自動プレイリストを作る」）:
//! - 雰囲気: ムードのタグ、ジャンル、テンポ（BPM）で選ぶ。
//! - おまかせ: ライブラリ全体から無作為に。
//! - 久しぶりの曲: 長く再生していない曲（再生の記録がなければ、ライブラリに古くからある曲）。
//! - 同期で追加した曲: ある機器の、ある同期で新しく入れた曲。
//!
//! 機器には、選んだプレイリストを音楽フォルダのいちばん上に `<名前>.m3u8` として置く
//! （中のパスは音楽フォルダからの相対パス）。

use crate::browse::{added_of, artist_of, title_of, track_id};
use crate::layout::sanitize_component;
use crate::library::{Library, Track};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

/// 雰囲気。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mood {
    /// 落ち着いた
    Calm,
    /// 明るい
    Bright,
    /// 元気
    Energetic,
    /// 切ない
    Wistful,
    /// 集中
    Focus,
    /// 眠る前
    Sleep,
}

/// テンポ。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tempo {
    /// こだわらない
    #[default]
    Any,
    /// ゆっくり（BPM 100 未満）
    Slow,
    /// ふつう（90〜130）
    Medium,
    /// 速い（120 以上）
    Fast,
}

/// 歌。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Vocals {
    /// こだわらない
    #[default]
    Any,
    /// 歌あり
    Vocal,
    /// 歌なし（インストゥルメンタル）
    Instrumental,
}

/// 自動プレイリストの選び方。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AutoRule {
    Mood {
        moods: Vec<Mood>,
        #[serde(default)]
        tempo: Tempo,
        #[serde(default)]
        vocals: Vocals,
    },
    Random,
    /// 最近追加した曲（ライブラリに入った時刻の新しい順）。
    Recent,
    /// 久しぶりの曲（`days` 日より前に再生した曲、または再生したことのない古い曲）。
    Forgotten {
        #[serde(default = "default_days")]
        days: u32,
    },
    /// 機器 `device` に、同期 `at`（UNIX 秒）で新しく入れた曲。
    SyncAdded {
        device: String,
        at: u64,
    },
    /// 最近再生した曲（再生した時刻の新しい順）。
    Played,
    /// よく聴く曲（再生した回数の多い順。同じ回数なら最近の順）。
    MostPlayed,
    /// アーティストのミックス：そのアーティストの曲に、同じジャンルのほかの曲を混ぜる。
    Artist {
        name: String,
    },
}

fn default_days() -> u32 {
    30
}

/// 自動プレイリストを選び直すとき。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Refresh {
    /// 機器を接続するたび
    #[default]
    OnConnect,
    /// 毎日
    Daily,
    /// 自分で選び直したときだけ
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PlaylistKind {
    /// 自分で作るプレイリスト。
    Manual { tracks: Vec<String> },
    /// 自動プレイリスト。`current` が今の曲、`previous` が 1 つ前に選んだ曲。
    Auto {
        rule: AutoRule,
        /// 曲数の上限（0 なら上限なし）。
        size: usize,
        refresh: Refresh,
        /// 選び直すとき、前回の曲を外す。
        exclude_previous: bool,
        #[serde(default)]
        current: Vec<String>,
        #[serde(default)]
        previous: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub kind: PlaylistKind,
    /// 作った時刻と、中身が最後に変わった時刻（UNIX 秒）。
    pub created: u64,
    pub updated: u64,
}

impl Playlist {
    /// 今の曲（id の並び）。
    pub fn tracks(&self) -> &[String] {
        match &self.kind {
            PlaylistKind::Manual { tracks } => tracks,
            PlaylistKind::Auto { current, .. } => current,
        }
    }

    pub fn is_auto(&self) -> bool {
        matches!(self.kind, PlaylistKind::Auto { .. })
    }
}

/// 同期で新しく入れた曲の記録（「同期で追加した曲」の自動プレイリストのもと）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncAdded {
    pub device: String,
    pub at: u64,
    pub tracks: Vec<String>,
}

/// 同期で残しておく記録の数（機器ごと）。
const KEEP_SYNC_ADDED: usize = 20;

/// `playlists.json` の中身。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistStore {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub lists: Vec<Playlist>,
    /// 曲の id → 最後に再生した時刻（UNIX 秒）。
    #[serde(default)]
    pub played: BTreeMap<String, u64>,
    /// 曲の id → 再生した回数。
    #[serde(default)]
    pub play_counts: BTreeMap<String, u32>,
    #[serde(default)]
    pub sync_added: Vec<SyncAdded>,
    /// 機器の ID → MTO が機器に置いたプレイリストのファイル名。これ以外のファイルには触れない。
    #[serde(default)]
    pub written: BTreeMap<String, Vec<String>>,
    /// お気に入りのプレイリスト（自分で作るプレイリストの1つ）の id。初めて ♡ を押したときに作る。
    #[serde(default)]
    pub favorites_id: Option<String>,
}

impl PlaylistStore {
    /// 曲を指す値（プレイリストの曲、再生の記録、同期で追加した曲）を書き換える。
    /// `f` が None を返すものはそのまま。
    pub fn map_tracks(&mut self, f: impl Fn(&str) -> Option<String>) {
        let one = |s: &mut String| {
            if let Some(n) = f(s) {
                *s = n;
            }
        };
        for l in &mut self.lists {
            match &mut l.kind {
                PlaylistKind::Manual { tracks } => tracks.iter_mut().for_each(one),
                PlaylistKind::Auto {
                    current, previous, ..
                } => {
                    current.iter_mut().for_each(one);
                    previous.iter_mut().for_each(one);
                }
            }
        }
        for s in &mut self.sync_added {
            s.tracks.iter_mut().for_each(one);
        }
        let rekey = |m: &mut BTreeMap<String, u64>| {
            *m = std::mem::take(m)
                .into_iter()
                .map(|(k, v)| (f(&k).unwrap_or(k), v))
                .fold(BTreeMap::new(), |mut acc, (k, v)| {
                    let e = acc.entry(k).or_insert(v);
                    *e = (*e).max(v);
                    acc
                });
        };
        rekey(&mut self.played);
        self.play_counts = std::mem::take(&mut self.play_counts)
            .into_iter()
            .map(|(k, v)| (f(&k).unwrap_or(k), v))
            .fold(BTreeMap::new(), |mut acc, (k, v)| {
                *acc.entry(k).or_insert(0) += v;
                acc
            });
    }

    /// 既定の置き場所（設定ファイルと同じフォルダ）。
    pub fn default_path() -> PathBuf {
        crate::settings::Settings::default_path().with_file_name("playlists.json")
    }

    /// 読む。なければ空。壊れていたら空にして、壊れたファイルは `.broken` として残す。
    pub fn load_from(path: &Path) -> io::Result<Self> {
        match std::fs::read(path) {
            Ok(b) => match serde_json::from_slice(&b) {
                Ok(s) => Ok(s),
                Err(_) => {
                    let _ = std::fs::rename(path, path.with_extension("json.broken"));
                    Ok(Self::default())
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// 書く。書きかけで壊れないよう、別の名前に書いてから置き換える。
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(self).map_err(io::Error::other)?,
        )?;
        std::fs::rename(&tmp, path)
    }

    pub fn get(&self, id: &str) -> Option<&Playlist> {
        self.lists.iter().find(|p| p.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Playlist> {
        self.lists.iter_mut().find(|p| p.id == id)
    }

    /// 自分で作るプレイリストを足す。返り値は新しい id。
    pub fn create_manual(&mut self, name: &str, tracks: Vec<String>, now: u64) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        self.lists.push(Playlist {
            id: id.clone(),
            name: name.trim().to_string(),
            kind: PlaylistKind::Manual { tracks },
            created: now,
            updated: now,
        });
        id
    }

    /// お気に入りの曲（新しく入れた順）。
    pub fn favorites(&self) -> Vec<String> {
        self.favorites_id
            .as_deref()
            .and_then(|id| self.get(id))
            .map(|p| p.tracks().iter().rev().cloned().collect())
            .unwrap_or_default()
    }

    /// 曲をお気に入りに入れる・外す。プレイリストがなければ `name` で作る。
    pub fn set_favorite(&mut self, track: &str, on: bool, name: &str, now: u64) {
        let id = match self
            .favorites_id
            .clone()
            .filter(|id| self.get(id).is_some_and(|p| !p.is_auto()))
        {
            Some(id) => id,
            None if !on => return,
            None => {
                let id = self.create_manual(name, Vec::new(), now);
                self.favorites_id = Some(id.clone());
                id
            }
        };
        let mut t = self
            .get(&id)
            .map(|p| p.tracks().to_vec())
            .unwrap_or_default();
        t.retain(|x| x != track);
        if on {
            t.push(track.to_string());
        }
        self.set_tracks(&id, t, now);
    }

    /// 自動プレイリストを足し、すぐ曲を選ぶ。返り値は新しい id。
    #[allow(clippy::too_many_arguments)]
    pub fn create_auto(
        &mut self,
        name: &str,
        rule: AutoRule,
        size: usize,
        refresh: Refresh,
        exclude_previous: bool,
        lib: &Library,
        now: u64,
        seed: u64,
    ) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        self.lists.push(Playlist {
            id: id.clone(),
            name: name.trim().to_string(),
            kind: PlaylistKind::Auto {
                rule,
                size,
                refresh,
                exclude_previous,
                current: Vec::new(),
                previous: Vec::new(),
            },
            created: now,
            updated: now,
        });
        self.refresh(&id, lib, now, seed);
        id
    }

    /// 消す。機器に置いたファイルは、次の同期で片付ける。
    pub fn delete(&mut self, id: &str) -> bool {
        let n = self.lists.len();
        self.lists.retain(|p| p.id != id);
        self.lists.len() != n
    }

    /// 自分で作るプレイリストの曲を置き換える（足す・外す・並べ替えは画面側で並びを作って渡す）。
    pub fn set_tracks(&mut self, id: &str, tracks: Vec<String>, now: u64) -> bool {
        match self.get_mut(id) {
            Some(Playlist {
                kind: PlaylistKind::Manual { tracks: t },
                updated,
                ..
            }) => {
                *t = tracks;
                *updated = now;
                true
            }
            _ => false,
        }
    }

    /// 自動プレイリストの曲を選び直す。前回の曲は `previous` に残す。
    pub fn refresh(&mut self, id: &str, lib: &Library, now: u64, seed: u64) -> bool {
        let played = self.played.clone();
        let counts = self.play_counts.clone();
        let sync_added = self.sync_added.clone();
        let Some(p) = self.get_mut(id) else {
            return false;
        };
        let PlaylistKind::Auto {
            rule,
            size,
            exclude_previous,
            current,
            previous,
            ..
        } = &mut p.kind
        else {
            return false;
        };
        let exclude: HashSet<String> = if *exclude_previous {
            current.iter().cloned().collect()
        } else {
            HashSet::new()
        };
        let ctx = PickContext {
            played: &played,
            counts: &counts,
            sync_added: &sync_added,
            now,
        };
        let mut picked = pick(lib, rule, *size, &exclude, &ctx, seed);
        // 前回の曲を外すと足りないときは、前回の曲からも足す（曲の少ないライブラリでも空にしない）。
        if *size > 0 && picked.len() < *size && !exclude.is_empty() {
            let more = pick(lib, rule, *size, &HashSet::new(), &ctx, seed ^ 0x5555);
            for m in more {
                if picked.len() >= *size {
                    break;
                }
                if !picked.contains(&m) {
                    picked.push(m);
                }
            }
        }
        *previous = std::mem::replace(current, picked);
        p.updated = now;
        true
    }

    /// 選び直しの時期が来た自動プレイリストを選び直す。
    /// `connected` は、今つながった機器に入れるプレイリストを選び直すときに true。返り値は選び直した id。
    pub fn refresh_due(
        &mut self,
        ids: &[String],
        lib: &Library,
        now: u64,
        connected: bool,
        seed: u64,
    ) -> Vec<String> {
        let due: Vec<String> = self
            .lists
            .iter()
            .filter(|p| ids.contains(&p.id))
            .filter(|p| match &p.kind {
                PlaylistKind::Auto { refresh, .. } => match refresh {
                    Refresh::OnConnect => connected,
                    Refresh::Daily => now / 86_400 != p.updated / 86_400,
                    Refresh::Manual => false,
                },
                PlaylistKind::Manual { .. } => false,
            })
            .map(|p| p.id.clone())
            .collect();
        for (i, id) in due.iter().enumerate() {
            self.refresh(id, lib, now, seed.wrapping_add(i as u64));
        }
        due
    }

    /// 曲を再生した（最後に再生した時刻と回数を残す）。
    pub fn record_play(&mut self, track: &str, now: u64) {
        self.played.insert(track.to_string(), now);
        *self.play_counts.entry(track.to_string()).or_default() += 1;
    }

    /// 同期で新しく入れた曲を残す。機器ごとに新しいものから `KEEP_SYNC_ADDED` 回分だけ。
    pub fn record_sync(&mut self, device: &str, at: u64, tracks: Vec<String>) {
        if tracks.is_empty() {
            return;
        }
        self.sync_added.push(SyncAdded {
            device: device.to_string(),
            at,
            tracks,
        });
        let mut seen = 0;
        let mut keep = vec![true; self.sync_added.len()];
        for (i, s) in self.sync_added.iter().enumerate().rev() {
            if s.device == device {
                seen += 1;
                keep[i] = seen <= KEEP_SYNC_ADDED;
            }
        }
        let mut it = keep.into_iter();
        self.sync_added.retain(|_| it.next().unwrap_or(true));
    }
}

struct PickContext<'a> {
    played: &'a BTreeMap<String, u64>,
    counts: &'a BTreeMap<String, u32>,
    sync_added: &'a [SyncAdded],
    now: u64,
}

/// 選び方に合う曲を選ぶ（`size` が 0 なら全部）。
fn pick(
    lib: &Library,
    rule: &AutoRule,
    size: usize,
    exclude: &HashSet<String>,
    ctx: &PickContext,
    seed: u64,
) -> Vec<String> {
    let mut rng = Rng(seed | 1);
    let ids: Vec<String> = lib.tracks.iter().map(track_id).collect();
    let usable = |i: usize| !exclude.contains(&ids[i]);
    let mut out: Vec<usize> = match rule {
        AutoRule::Random => {
            let mut v: Vec<usize> = (0..lib.tracks.len()).filter(|&i| usable(i)).collect();
            rng.shuffle(&mut v);
            v
        }
        AutoRule::Mood {
            moods,
            tempo,
            vocals,
        } => {
            // 合う度合いで組に分け、組の中は無作為に。度合いの高い組から取る。
            let mut scored: Vec<(u32, usize)> = (0..lib.tracks.len())
                .filter(|&i| usable(i))
                .filter_map(|i| mood_score(&lib.tracks[i], moods, *tempo, *vocals).map(|s| (s, i)))
                .collect();
            rng.shuffle(&mut scored);
            scored.sort_by_key(|s| std::cmp::Reverse(s.0));
            scored.into_iter().map(|(_, i)| i).collect()
        }
        AutoRule::Recent => {
            let mut v: Vec<(u64, usize)> = (0..lib.tracks.len())
                .filter(|&i| usable(i))
                .filter_map(|i| added_of(&lib.tracks[i]).map(|t| (t, i)))
                .collect();
            v.sort_by_key(|&(t, i)| (std::cmp::Reverse(t), i));
            v.into_iter().map(|(_, i)| i).collect()
        }
        AutoRule::Forgotten { days } => {
            let limit = ctx.now.saturating_sub(*days as u64 * 86_400);
            // 最後に再生した時刻（再生したことがなければライブラリに入った時刻）の古い順。
            let mut v: Vec<(u64, usize)> = (0..lib.tracks.len())
                .filter(|&i| usable(i))
                .map(|i| {
                    let t = ctx
                        .played
                        .get(&ids[i])
                        .copied()
                        .or_else(|| added_of(&lib.tracks[i]))
                        .unwrap_or(0);
                    (t, i)
                })
                .filter(|(t, _)| *t <= limit)
                .collect();
            rng.shuffle(&mut v);
            // 同じ日のものは無作為な順のまま、日の古い順に並べる。
            v.sort_by_key(|(t, _)| t / 86_400);
            v.into_iter().map(|(_, i)| i).collect()
        }
        AutoRule::Played => {
            let mut v: Vec<(u64, usize)> = (0..lib.tracks.len())
                .filter(|&i| usable(i))
                .filter_map(|i| ctx.played.get(&ids[i]).map(|&t| (t, i)))
                .collect();
            v.sort_by_key(|&(t, i)| (std::cmp::Reverse(t), i));
            v.into_iter().map(|(_, i)| i).collect()
        }
        AutoRule::MostPlayed => {
            let mut v: Vec<(u32, u64, usize)> = (0..lib.tracks.len())
                .filter(|&i| usable(i))
                .filter_map(|i| {
                    let n = ctx.counts.get(&ids[i]).copied().unwrap_or(0);
                    (n > 0).then(|| (n, ctx.played.get(&ids[i]).copied().unwrap_or(0), i))
                })
                .collect();
            v.sort_by_key(|&(n, t, i)| (std::cmp::Reverse(n), std::cmp::Reverse(t), i));
            v.into_iter().map(|(_, _, i)| i).collect()
        }
        AutoRule::Artist { name } => {
            let want = name.trim().to_lowercase();
            let of = |t: &Track| {
                [&t.tags.album_artist, &t.tags.artist].iter().any(|a| {
                    a.as_deref()
                        .is_some_and(|a| a.trim().to_lowercase() == want)
                })
            };
            let mut own: Vec<usize> = (0..lib.tracks.len())
                .filter(|&i| usable(i) && of(&lib.tracks[i]))
                .collect();
            let genres: HashSet<String> = own
                .iter()
                .filter_map(|&i| lib.tracks[i].extra.genre.as_deref())
                .map(|g| g.trim().to_lowercase())
                .filter(|g| !g.is_empty())
                .collect();
            let mut near: Vec<usize> = (0..lib.tracks.len())
                .filter(|&i| usable(i) && !of(&lib.tracks[i]))
                .filter(|&i| {
                    lib.tracks[i]
                        .extra
                        .genre
                        .as_deref()
                        .is_some_and(|g| genres.contains(&g.trim().to_lowercase()))
                })
                .collect();
            rng.shuffle(&mut own);
            rng.shuffle(&mut near);
            // そのアーティストの曲 2 曲ごとに、同じジャンルの曲を 1 曲はさむ。
            let mut v = Vec::with_capacity(own.len() + near.len());
            let mut near = near.into_iter();
            for (k, i) in own.into_iter().enumerate() {
                v.push(i);
                if k % 2 == 1
                    && let Some(j) = near.next()
                {
                    v.push(j);
                }
            }
            v.extend(near.take(v.len() / 2));
            v
        }
        AutoRule::SyncAdded { device, at } => {
            let want: Vec<&String> = ctx
                .sync_added
                .iter()
                .filter(|s| s.device == *device && s.at == *at)
                .flat_map(|s| s.tracks.iter())
                .collect();
            let pos: HashMap<&String, usize> =
                ids.iter().enumerate().map(|(i, id)| (id, i)).collect();
            want.into_iter()
                .filter_map(|id| pos.get(id).copied())
                .filter(|&i| usable(i))
                .collect()
        }
    };
    if size > 0 {
        out.truncate(size);
    }
    out.into_iter().map(|i| ids[i].clone()).collect()
}

/// 雰囲気ごとの、ジャンルの手がかり（小文字で、含まれていれば合う）とテンポの範囲。
fn mood_hints(m: Mood) -> (&'static [&'static str], (u32, u32)) {
    match m {
        Mood::Calm => (
            &[
                "ambient",
                "acoustic",
                "jazz",
                "classical",
                "folk",
                "bossa",
                "lo-fi",
                "lofi",
                "chill",
                "new age",
                "piano",
                "easy listening",
                "soundtrack",
                "ヒーリング",
            ],
            (50, 105),
        ),
        Mood::Bright => (
            &[
                "pop",
                "city pop",
                "funk",
                "disco",
                "soul",
                "swing",
                "reggae",
                "latin",
                "ska",
                "アイドル",
            ],
            (95, 135),
        ),
        Mood::Energetic => (
            &[
                "rock",
                "dance",
                "electronic",
                "edm",
                "house",
                "techno",
                "punk",
                "metal",
                "drum",
                "hip hop",
                "hip-hop",
                "anime",
                "アニメ",
                "trance",
            ],
            (118, 200),
        ),
        Mood::Wistful => (
            &[
                "ballad",
                "バラード",
                "r&b",
                "indie",
                "emo",
                "blues",
                "singer-songwriter",
                "shoegaze",
                "post-rock",
                "soundtrack",
            ],
            (60, 110),
        ),
        Mood::Focus => (
            &[
                "classical",
                "ambient",
                "post-rock",
                "soundtrack",
                "lo-fi",
                "lofi",
                "minimal",
                "electronica",
                "piano",
                "instrumental",
                "game",
                "ゲーム",
            ],
            (60, 125),
        ),
        Mood::Sleep => (
            &[
                "ambient",
                "classical",
                "piano",
                "new age",
                "ヒーリング",
                "lullaby",
                "drone",
                "acoustic",
            ],
            (40, 85),
        ),
    }
}

/// ムードのタグの言葉（小文字で、含まれていれば合う）。
fn mood_tag_words(m: Mood) -> &'static [&'static str] {
    match m {
        Mood::Calm => &["calm", "relax", "mellow", "peaceful", "落ち着"],
        Mood::Bright => &["happy", "bright", "cheerful", "uplifting", "明る"],
        Mood::Energetic => &["energetic", "aggressive", "upbeat", "party", "元気"],
        Mood::Wistful => &["sad", "melanchol", "wistful", "nostalg", "切な"],
        Mood::Focus => &["focus", "study", "concentrat", "集中"],
        Mood::Sleep => &["sleep", "dream", "night", "眠"],
    }
}

fn is_instrumental(t: &Track) -> bool {
    let words = [
        "instrumental",
        "inst.",
        "(inst)",
        "off vocal",
        "karaoke",
        "カラオケ",
        "オフボーカル",
    ];
    let title = title_of(t).to_lowercase();
    let genre = t.extra.genre.as_deref().unwrap_or("").to_lowercase();
    words.iter().any(|w| title.contains(w))
        || [
            "classical",
            "instrumental",
            "soundtrack",
            "ambient",
            "post-rock",
        ]
        .iter()
        .any(|g| genre.contains(g))
}

fn tempo_ok(bpm: Option<u32>, tempo: Tempo) -> bool {
    match (tempo, bpm) {
        (Tempo::Any, _) | (_, None) => true,
        (Tempo::Slow, Some(b)) => b < 100,
        (Tempo::Medium, Some(b)) => (90..=130).contains(&b),
        (Tempo::Fast, Some(b)) => b >= 120,
    }
}

/// 曲が雰囲気に合う度合い。合わなければ None。
/// ムードのタグが合えば 3、ジャンルが合えば 2、テンポだけが範囲に入れば 1 を足す。
fn mood_score(t: &Track, moods: &[Mood], tempo: Tempo, vocals: Vocals) -> Option<u32> {
    let bpm = t.extra.bpm;
    if !tempo_ok(bpm, tempo) {
        return None;
    }
    // BPM がない曲は、テンポを指定したとき、ジャンルかムードのタグで合っていることを求める。
    match vocals {
        Vocals::Any => {}
        Vocals::Vocal if is_instrumental(t) => return None,
        Vocals::Instrumental if !is_instrumental(t) => return None,
        _ => {}
    }
    let genre = t.extra.genre.as_deref().unwrap_or("").to_lowercase();
    let mood_tag = t.extra.mood.as_deref().unwrap_or("").to_lowercase();
    let mut best = 0;
    for &m in moods {
        let (genres, (lo, hi)) = mood_hints(m);
        let mut s = 0;
        if !mood_tag.is_empty() && mood_tag_words(m).iter().any(|w| mood_tag.contains(w)) {
            s += 3;
        }
        if !genre.is_empty() && genres.iter().any(|g| genre.contains(g)) {
            s += 2;
        }
        let in_range = bpm.is_some_and(|b| (lo..=hi).contains(&b));
        // テンポが雰囲気の範囲から大きく外れていれば合わない（ムードのタグが合っていれば残す）。
        if bpm.is_some() && !in_range && s < 3 {
            continue;
        }
        if in_range {
            s += 1;
        }
        // テンポだけでは選ばない（ジャンルかムードのタグのどちらかが要る）。
        if s >= 2 {
            best = best.max(s);
        }
    }
    (best > 0).then_some(best)
}

/// 曲の数と長さ（自動プレイリストの「今接続すると入る曲」など）。
pub fn summary(lib: &Library, ids: &[String]) -> (usize, u64) {
    let pos: HashMap<String, usize> = lib
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| (track_id(t), i))
        .collect();
    let found: Vec<usize> = ids.iter().filter_map(|id| pos.get(id).copied()).collect();
    (
        found.len(),
        found.iter().map(|&i| lib.tracks[i].duration_ms).sum(),
    )
}

/// 自動プレイリストを作る前に、選ばれる曲を試しに出す（保存しない）。
pub fn preview(
    store: &PlaylistStore,
    lib: &Library,
    rule: &AutoRule,
    size: usize,
    now: u64,
    seed: u64,
) -> Vec<String> {
    let ctx = PickContext {
        played: &store.played,
        counts: &store.play_counts,
        sync_added: &store.sync_added,
        now,
    };
    pick(lib, rule, size, &HashSet::new(), &ctx, seed)
}

/// 機器に置くプレイリストのファイル名（`<名前>.m3u8`。ファイル名に使えない文字は置き換える）。
pub fn file_name(name: &str) -> String {
    let base = if name.trim().is_empty() {
        "Playlist".to_string()
    } else {
        sanitize_component(name.trim())
    };
    format!("{base}.m3u8")
}

/// プレイリスト 1 つ分の M3U8 の中身。`entries` は（音楽フォルダからの相対パス, 曲）。
/// パスの区切りは `/`（Android も DAP も読める）。
pub fn m3u8(entries: &[(Vec<String>, &Track)]) -> Vec<u8> {
    let mut s = String::from("#EXTM3U\n");
    for (path, t) in entries {
        s += &format!(
            "#EXTINF:{},{} - {}\n{}\n",
            t.duration_ms / 1000,
            artist_of(t).replace(['\r', '\n'], " "),
            title_of(t).replace(['\r', '\n'], " "),
            path.join("/")
        );
    }
    s.into_bytes()
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64。曲を選ぶだけなので、これで足りる。
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::tests::{lib, t};

    fn with_bpm(mut tr: Track, bpm: u32) -> Track {
        tr.extra.bpm = Some(bpm);
        tr
    }

    #[test]
    fn manual_playlists_keep_order_and_round_trip() {
        let mut s = PlaylistStore::default();
        let id = s.create_manual(" 夜の作業用 ", vec!["b".into(), "a".into()], 10);
        assert_eq!(s.get(&id).unwrap().name, "夜の作業用");
        assert!(s.set_tracks(&id, vec!["a".into(), "c".into()], 20));
        assert_eq!(s.get(&id).unwrap().tracks(), ["a", "c"]);
        let dir = std::env::temp_dir().join(format!("mto-pl-{}", uuid::Uuid::new_v4()));
        let path = dir.join("playlists.json");
        s.save_to(&path).unwrap();
        assert_eq!(PlaylistStore::load_from(&path).unwrap(), s);
        std::fs::remove_dir_all(dir).unwrap();
        assert!(s.delete(&id));
        assert!(s.lists.is_empty());
    }

    #[test]
    fn random_respects_size_and_excludes_previous() {
        let l = lib();
        let mut s = PlaylistStore::default();
        let id = s.create_auto(
            "おまかせ",
            AutoRule::Random,
            2,
            Refresh::OnConnect,
            true,
            &l,
            0,
            7,
        );
        let first = s.get(&id).unwrap().tracks().to_vec();
        assert_eq!(first.len(), 2);
        s.refresh(&id, &l, 1, 8);
        let second = s.get(&id).unwrap().tracks().to_vec();
        assert_eq!(second.len(), 2);
        assert!(second.iter().all(|x| !first.contains(x)));
        // つないだときだけ選び直す。
        assert!(
            s.refresh_due(std::slice::from_ref(&id), &l, 2, false, 1)
                .is_empty()
        );
        assert_eq!(
            s.refresh_due(std::slice::from_ref(&id), &l, 2, true, 1),
            [id]
        );
    }

    #[test]
    fn mood_uses_tags_genre_and_tempo() {
        let mut l = lib();
        l.tracks[0] = with_bpm(l.tracks[0].clone(), 128); // Pop, 速い
        l.tracks[2] = with_bpm(l.tracks[2].clone(), 70); // Ambient, ゆっくり
        let mut tagged = t("x/calm.flac", "Calm one", "X", "Y", 1, None, None, 5);
        tagged.extra.mood = Some("Calm".into());
        l.tracks.push(tagged);
        let s = PlaylistStore::default();
        let calm = AutoRule::Mood {
            moods: vec![Mood::Calm],
            tempo: Tempo::Slow,
            vocals: Vocals::Any,
        };
        let mut got = preview(&s, &l, &calm, 0, 0, 3);
        got.sort();
        // ムードのタグの曲と、ジャンルとテンポの合う曲。速い Pop は入らない。
        assert_eq!(got, ["Hikari/Night/01 Moon.flac", "x/calm.flac"]);
        let bright = AutoRule::Mood {
            moods: vec![Mood::Bright],
            tempo: Tempo::Any,
            vocals: Vocals::Any,
        };
        let got = preview(&s, &l, &bright, 0, 0, 3);
        assert!(got.contains(&"Aoi/Blue/01 Sea.flac".to_string()));
        assert!(!got.contains(&"Hikari/Night/01 Moon.flac".to_string()));
        let instrumental = AutoRule::Mood {
            moods: vec![Mood::Calm],
            tempo: Tempo::Any,
            vocals: Vocals::Instrumental,
        };
        assert_eq!(
            preview(&s, &l, &instrumental, 0, 0, 3),
            ["Hikari/Night/01 Moon.flac"]
        );
    }

    #[test]
    fn played_most_played_and_artist_mix() {
        let mut l = lib();
        l.tracks = vec![
            t("a.flac", "A", "Aoi", "x", 1, Some("Pop"), None, 1),
            t("b.flac", "B", "Aoi", "x", 2, Some("Pop"), None, 1),
            t("c.flac", "C", "Ren", "y", 1, Some("pop"), None, 1),
            t("d.flac", "D", "Kai", "z", 1, Some("Jazz"), None, 1),
        ];
        let mut s = PlaylistStore::default();
        s.record_play("b.flac", 10);
        s.record_play("a.flac", 20);
        s.record_play("b.flac", 30);
        s.record_play("a.flac", 40);
        s.record_play("a.flac", 50);
        // 最近再生した順。再生していない曲は入らない。
        assert_eq!(
            preview(&s, &l, &AutoRule::Played, 0, 60, 1),
            ["a.flac", "b.flac"]
        );
        // 回数の多い順。
        assert_eq!(
            preview(&s, &l, &AutoRule::MostPlayed, 0, 60, 1),
            ["a.flac", "b.flac"]
        );
        // そのアーティストの曲に、同じジャンル（大文字小文字は問わない）の曲を混ぜる。別のジャンルは入らない。
        let mix = preview(&s, &l, &AutoRule::Artist { name: "aoi".into() }, 0, 60, 7);
        let mut sorted = mix.clone();
        sorted.sort();
        assert_eq!(sorted, ["a.flac", "b.flac", "c.flac"]);
    }

    #[test]
    fn recent_is_newest_first() {
        let mut l = lib();
        l.tracks = vec![
            t("a.flac", "A", "x", "", 1, None, None, 100),
            t("b.flac", "B", "x", "", 1, None, None, 300),
            t("c.flac", "C", "x", "", 1, None, None, 200),
        ];
        let s = PlaylistStore::default();
        assert_eq!(
            preview(&s, &l, &AutoRule::Recent, 2, 0, 1),
            ["b.flac", "c.flac"]
        );
    }

    #[test]
    fn forgotten_and_sync_added() {
        let l = lib();
        let mut s = PlaylistStore::default();
        let day = 86_400;
        // Sea は最近再生した。ほかは再生したことがない（入った時刻は 0 日目）。
        s.record_play("Aoi/Blue/01 Sea.flac", 40 * day);
        let got = preview(&s, &l, &AutoRule::Forgotten { days: 30 }, 0, 41 * day, 1);
        assert_eq!(got.len(), 3);
        assert!(!got.contains(&"Aoi/Blue/01 Sea.flac".to_string()));
        assert_eq!(s.play_counts["Aoi/Blue/01 Sea.flac"], 1);

        s.record_sync("dev", 100, vec!["loose.flac".into(), "gone.flac".into()]);
        let got = preview(
            &s,
            &l,
            &AutoRule::SyncAdded {
                device: "dev".into(),
                at: 100,
            },
            0,
            0,
            1,
        );
        assert_eq!(got, ["loose.flac"]);
        for i in 0..30 {
            s.record_sync("dev", 200 + i, vec!["a".into()]);
        }
        assert_eq!(
            s.sync_added.iter().filter(|x| x.device == "dev").count(),
            KEEP_SYNC_ADDED
        );
    }

    #[test]
    fn m3u8_uses_forward_slashes_and_safe_names() {
        let l = lib();
        let body = String::from_utf8(m3u8(&[(
            vec!["Aoi".into(), "Blue".into(), "01 Sea.flac".into()],
            &l.tracks[0],
        )]))
        .unwrap();
        assert_eq!(
            body,
            "#EXTM3U\n#EXTINF:200,Aoi - Sea\nAoi/Blue/01 Sea.flac\n"
        );
        assert_eq!(
            file_name("夜/に:聴く"),
            format!("{}.m3u8", sanitize_component("夜/に:聴く"))
        );
        assert_eq!(file_name(""), "Playlist.m3u8");
    }
}
