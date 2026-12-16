//! 再生。曲は FFmpeg でほどき（PCM にして）、cpal で Windows の既定の出力に流す。
//!
//! - 音を流すスレッド（cpal のストリームを持つ）と、ほどくスレッド（FFmpeg を読む）の2つを使う。
//!   間はロックのない輪のバッファ（2ch の f32）でつなぐ。
//! - ほどくスレッドは、曲が終わるとすぐ次の曲をほどき始める（曲と曲の間に隙間を作らない）。
//!   そのため再生の順番は聞こえている曲より先に進む。画面に出す曲と位置は、バッファの中の
//!   「ここから次の曲」の印と、流し終えた量から求める。
//! - 一時停止はストリームを止めずに無音を流す（輪のバッファを空にするときに待てるように）。
//! - 出口（output.rs）は共有モードか排他モード。出力の周波数は設定（アップサンプリング）か機器の周波数。
//!   曲は元の周波数のままほどき、違えば rubato で変換する（resample.rs）。元の周波数が分からない曲だけ
//!   FFmpeg に変換させる。

mod output;

use crate::resample::Converter;
use crate::{AppState, Res, blocking, ensure_library, err, find_ffmpeg, rel_key};
use mto_core::library::{self, Library};
use mto_core::queue::{Queue, Repeat};
use mto_core::settings::PlaybackSettings;
use mto_core::transcode::Ffmpeg;
use ringbuf::traits::{Observer, Producer, Split};
use ringbuf::{HeapProd, HeapRb};
use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// ほどく側が少し先まで用意しておく量（秒）。
const BUFFER_SECS: usize = 2;
/// 輪のバッファの大きさ（いちばん高い出力の周波数で BUFFER_SECS 秒分）。
const BUFFER_SAMPLES: usize = 192_000 * 2 * BUFFER_SECS;
/// 「前の曲」で、これより進んでいたら曲の頭に戻す。
const PREV_RESTARTS_AFTER_MS: u64 = 3000;

/// 曲の情報（再生に要るものだけ）。
#[derive(Clone)]
struct TrackInfo {
    path: PathBuf,
    len_ms: u64,
    title: String,
    artist: String,
    album_key: String,
    /// 元のサンプリング周波数。分からなければ None（そのときは FFmpeg に出力の周波数でほどかせる）。
    rate: Option<u32>,
    /// 形式の名前（FLAC など）と量子化ビット数。再生中の画面に出す。
    codec: String,
    bits: Option<u8>,
}

/// バッファの中の「ここから次の曲」の印。
#[derive(Clone)]
struct Mark {
    /// 流し始めのサンプルの通し番号（2ch で2つずつ進む）。
    at: u64,
    id: String,
    start_ms: u64,
    /// 再生順の何番目か。
    queue_pos: usize,
}

/// ほどくスレッドへの頼みごと。
struct Job {
    id: String,
    start_ms: u64,
}

struct Ctl {
    queue: Queue,
    tracks: HashMap<String, TrackInfo>,
    job: Option<Job>,
    marks: Vec<Mark>,
    /// 最後の曲を流し終える位置。そこを過ぎたら止まっている。
    end_at: Option<u64>,
    ffmpeg: Option<Ffmpeg>,
    /// 再生待ちが終わったあとに流す曲（自動再生）。曲の情報は `tracks` に入れてある。
    autoplay: Vec<String>,
    /// 自動再生で列に移した曲。再生待ちで「自動再生」の下に並べる。列を置き換えたら空にする。
    auto_ids: std::collections::HashSet<String>,
    /// 自動再生の曲を選ぶためのライブラリ。
    lib: Option<Arc<Library>>,
    /// 前回の続き（起動したときに戻した曲の位置）。まだ鳴らしておらず、再生を押すとここから始める。
    resume: Option<u64>,
}

/// 自動再生で先に選んでおく曲の数。
const AUTOPLAY: usize = 20;

impl Ctl {
    /// 自動再生の曲を選び直す。再生待ちの曲と同じアーティスト、次に同じジャンルの曲を、
    /// 再生待ちにない曲から混ぜて選ぶ。
    fn refill_autoplay(&mut self) {
        let Some(lib) = self.lib.clone() else {
            return;
        };
        let in_queue: std::collections::HashSet<&str> = self.queue.in_order().into_iter().collect();
        let artists: std::collections::HashSet<String> = self
            .queue
            .in_order()
            .iter()
            .filter_map(|id| self.tracks.get(*id))
            .map(|i| i.artist.to_lowercase())
            .filter(|a| !a.is_empty())
            .collect();
        let queue_paths: std::collections::HashSet<&PathBuf> = in_queue
            .iter()
            .filter_map(|id| self.tracks.get(*id).map(|i| &i.path))
            .collect();
        let genres: std::collections::HashSet<String> = lib
            .tracks
            .iter()
            .filter(|t| queue_paths.contains(&t.path))
            .filter_map(|t| t.extra.genre.as_ref().map(|g| g.to_lowercase()))
            .collect();
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64)
            | 1;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut scored: Vec<(u64, &library::Track)> = lib
            .tracks
            .iter()
            .filter(|t| !in_queue.contains(rel_key(t).as_str()))
            .map(|t| {
                let artist = t
                    .tags
                    .artist
                    .as_deref()
                    .or(t.tags.album_artist.as_deref())
                    .unwrap_or("")
                    .to_lowercase();
                let genre = t.extra.genre.as_deref().unwrap_or("").to_lowercase();
                let score = if artists.contains(&artist) {
                    2
                } else if !genre.is_empty() && genres.contains(&genre) {
                    1
                } else {
                    0
                };
                // 点の高い順。同じ点の中は混ぜる。
                ((score << 60) | (rnd() >> 4), t)
            })
            .collect();
        scored.sort_by_key(|a| std::cmp::Reverse(a.0));
        let picked: Vec<(String, TrackInfo)> = scored
            .into_iter()
            .take(AUTOPLAY)
            .map(|(_, t)| (rel_key(t), info_of(t)))
            .collect();
        self.autoplay = picked.iter().map(|(id, _)| id.clone()).collect();
        self.tracks.extend(picked);
    }

    /// 再生待ちが終わったとき、自動再生の曲を列の最後に移す。移したら true。
    fn take_autoplay(&mut self) -> bool {
        if self.autoplay.is_empty() || self.queue.repeat() != Repeat::Off {
            return false;
        }
        let ids = std::mem::take(&mut self.autoplay);
        self.auto_ids.extend(ids.iter().cloned());
        self.queue.append(ids);
        self.refill_autoplay();
        true
    }
}

/// スレッドの間で分け合うもの。
struct Shared {
    ctl: Mutex<Ctl>,
    wake: Condvar,
    paused: AtomicBool,
    /// 流し終えた（または捨てた）サンプルの数。
    consumed: AtomicU64,
    /// バッファに入れたサンプルの数。
    pushed: AtomicU64,
    /// 頼みごとが来るたびに増える。ほどく側はこれが変わったら今の曲をやめる。
    generation: AtomicU64,
    flush_req: AtomicU64,
    flush_ack: AtomicU64,
    /// 出力のサンプリング周波数。
    rate: AtomicU64,
    /// 音量（0.0〜1.0 の f32 をビットのまま入れる）。画面のつまみの位置で、掛ける倍率はその 2 乗。
    volume: AtomicU32,
    /// 最後に再生の記録へ書いた曲（同じ曲を何度も数えないため）。
    recorded: Mutex<Option<(String, u64)>>,
    /// 出口への頼みごと（output.rs）。
    out: Mutex<output::OutCtl>,
    out_cv: Condvar,
    /// 今、排他モードで出しているか。
    exclusive_on: AtomicBool,
    /// 周波数の変換を高い品質で行う。
    best: AtomicBool,
    /// 一時停止と再開のときに、音を短く絞る・戻すための今の大きさ（0.0〜1.0 の f32 のビット）。出口のスレッドだけが書く。
    level: AtomicU32,
}

/// 再生の状態（アプリに1つ）。
#[derive(Default)]
pub struct PlayerState {
    shared: Mutex<Option<Arc<Shared>>>,
}

/// 画面に送る今の状態。
#[derive(Serialize, Clone, PartialEq)]
pub struct PlayerView {
    pub(crate) id: Option<String>,
    pub(crate) title: String,
    pub(crate) artist: String,
    pub(crate) album_key: Option<String>,
    pub(crate) pos_ms: u64,
    pub(crate) len_ms: u64,
    pub(crate) playing: bool,
    pub(crate) shuffle: bool,
    pub(crate) repeat: Repeat,
    /// 音量（0.0〜1.0）。
    pub(crate) volume: f32,
    /// 曲の形式・元の周波数・ビット数。
    pub(crate) codec: Option<String>,
    pub(crate) rate: Option<u32>,
    pub(crate) bits: Option<u8>,
    /// 出力の周波数と、排他モードか。
    pub(crate) out_rate: u32,
    pub(crate) exclusive: bool,
}

impl Shared {
    fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }

    fn view(&self) -> PlayerView {
        let ctl = self.ctl.lock().unwrap();
        let c = self.consumed.load(Ordering::Acquire);
        let rate = self.rate.load(Ordering::Relaxed).max(1);
        let mark = ctl.marks.iter().rev().find(|m| m.at <= c);
        let ended = ctl.resume.is_none() && ctl.end_at.is_some_and(|e| c >= e);
        let (id, info, pos_ms) = match mark {
            Some(m) => {
                let info = ctl.tracks.get(&m.id);
                let pos = m.start_ms + (c - m.at) / 2 * 1000 / rate;
                (Some(m.id.clone()), info, pos)
            }
            None => {
                let id = ctl.queue.current().map(str::to_string);
                let info = id.as_ref().and_then(|i| ctl.tracks.get(i));
                (id, info, ctl.resume.unwrap_or(0))
            }
        };
        let len_ms = info.map_or(0, |i| i.len_ms);
        PlayerView {
            pos_ms: if ended {
                len_ms
            } else if len_ms > 0 {
                pos_ms.min(len_ms)
            } else {
                pos_ms
            },
            len_ms,
            title: info.map(|i| i.title.clone()).unwrap_or_default(),
            artist: info.map(|i| i.artist.clone()).unwrap_or_default(),
            album_key: info.map(|i| i.album_key.clone()),
            id,
            playing: mark.is_some() && !ended && !self.paused.load(Ordering::Relaxed),
            shuffle: ctl.queue.shuffle(),
            repeat: ctl.queue.repeat(),
            volume: self.volume(),
            codec: info.map(|i| i.codec.clone()),
            rate: info.and_then(|i| i.rate),
            bits: info.and_then(|i| i.bits),
            out_rate: rate as u32,
            exclusive: self.exclusive_on.load(Ordering::Relaxed),
        }
    }

    /// 聞こえている曲の印。
    fn heard(&self, ctl: &Ctl) -> Option<(Mark, u64)> {
        let c = self.consumed.load(Ordering::Acquire);
        let rate = self.rate.load(Ordering::Relaxed).max(1);
        ctl.marks
            .iter()
            .rev()
            .find(|m| m.at <= c)
            .map(|m| (m.clone(), m.start_ms + (c - m.at) / 2 * 1000 / rate))
    }

    /// ほどくスレッドに、`id` を `start_ms` から流すよう頼む。
    fn start(&self, ctl: &mut Ctl, id: String, start_ms: u64) {
        ctl.resume = None;
        ctl.job = Some(Job { id, start_ms });
        ctl.end_at = None;
        self.paused.store(false, Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.wake.notify_all();
    }

    /// すぐ止める（バッファに残っている分も捨てる）。
    fn stop(&self, ctl: &mut Ctl) {
        ctl.job = None;
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.flush_req.fetch_add(1, Ordering::AcqRel);
        ctl.end_at = Some(0);
        self.wake.notify_all();
    }
}

// ---- 音を流す ----

// ---- ほどく ----

fn decoder_loop(shared: Arc<Shared>, mut prod: HeapProd<f32>) {
    loop {
        let job = {
            let mut ctl = shared.ctl.lock().unwrap();
            loop {
                if let Some(j) = ctl.job.take() {
                    break j;
                }
                ctl = shared.wake.wait(ctl).unwrap();
            }
        };
        let generation = shared.generation.load(Ordering::Acquire);
        flush(&shared);
        let mut next = Some(job);
        let mut failures = 0usize;
        while let Some(Job { id, start_ms }) = next.take() {
            let (info, ffmpeg) = {
                let mut ctl = shared.ctl.lock().unwrap();
                let at = shared.pushed.load(Ordering::Acquire);
                let queue_pos = ctl.queue.position();
                // 捨てた先読みの印を消す。
                ctl.marks.retain(|m| m.at < at);
                ctl.marks.push(Mark {
                    at,
                    id: id.clone(),
                    start_ms,
                    queue_pos,
                });
                // 古い印は、聞こえている曲の印だけ残す。
                let c = shared.consumed.load(Ordering::Acquire);
                if let Some(keep) = ctl.marks.iter().rposition(|m| m.at <= c) {
                    ctl.marks.drain(..keep);
                }
                (ctl.tracks.get(&id).cloned(), ctl.ffmpeg.clone())
            };
            let rate = shared.rate.load(Ordering::Relaxed) as u32;
            let outcome = match (info, ffmpeg) {
                (Some(info), Some(ff)) => {
                    pump(&shared, &mut prod, &ff, &info, start_ms, rate, generation)
                }
                _ => Pumped::Failed,
            };
            match outcome {
                Pumped::Interrupted => break,
                Pumped::Finished | Pumped::Failed => {
                    if matches!(outcome, Pumped::Failed) {
                        failures += 1;
                    } else {
                        failures = 0;
                    }
                    let mut ctl = shared.ctl.lock().unwrap();
                    if shared.generation.load(Ordering::Acquire) != generation {
                        break;
                    }
                    let limit = ctl.queue.in_order().len().max(1);
                    next = if failures >= limit {
                        None
                    } else {
                        let mut id = ctl.queue.advance().map(str::to_string);
                        if id.is_none() && ctl.take_autoplay() {
                            id = ctl.queue.advance().map(str::to_string);
                        }
                        id.map(|id| Job { id, start_ms: 0 })
                    };
                    if next.is_none() {
                        ctl.end_at = Some(shared.pushed.load(Ordering::Acquire));
                    }
                }
            }
        }
    }
}

enum Pumped {
    Finished,
    Failed,
    Interrupted,
}

/// 1曲をほどいてバッファに入れる。
fn pump(
    shared: &Shared,
    prod: &mut HeapProd<f32>,
    ff: &Ffmpeg,
    info: &TrackInfo,
    start_ms: u64,
    rate: u32,
    generation: u64,
) -> Pumped {
    // 元の周波数でほどき、出力と違えば rubato で変換する。
    let src_rate = info.rate.unwrap_or(rate);
    let mut conv = Converter::new(src_rate, rate, shared.best.load(Ordering::Relaxed));
    // 先に用意しておく量は、出力の周波数で BUFFER_SECS 秒分まで。
    let ahead = (rate as usize * 2 * BUFFER_SECS).min(BUFFER_SAMPLES);
    let Ok(mut child) = ff.decode(&info.path, start_ms, src_rate) else {
        return Pumped::Failed;
    };
    let Some(mut out) = child.stdout.take() else {
        let _ = child.kill();
        return Pumped::Failed;
    };
    let mut bytes = vec![0u8; 64 * 1024];
    let mut carry = 0usize;
    let mut samples = vec![0f32; bytes.len() / 4];
    let mut any = false;
    // 変換したものをバッファに入れる。曲が替わった（世代が変わった）ら false。
    let mut emit = |data: &[f32]| -> bool {
        let mut done = 0;
        while done < data.len() {
            if shared.generation.load(Ordering::Acquire) != generation {
                return false;
            }
            let room = ahead.saturating_sub(prod.occupied_len());
            let end = (done + room).min(data.len());
            let k = if end > done {
                prod.push_slice(&data[done..end])
            } else {
                0
            };
            shared.pushed.fetch_add(k as u64, Ordering::AcqRel);
            done += k;
            if done < data.len() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        true
    };
    let result = loop {
        if shared.generation.load(Ordering::Acquire) != generation {
            break Pumped::Interrupted;
        }
        let n = match out.read(&mut bytes[carry..]) {
            Ok(0) => {
                if !any {
                    break Pumped::Failed;
                }
                // 2ch の途中で切れた端は捨て、変換器に残った分を押し出す。
                if let Some(c) = conv.as_mut()
                    && !c.finish(&mut emit)
                {
                    break Pumped::Interrupted;
                }
                break Pumped::Finished;
            }
            Ok(n) => n,
            Err(_) => break Pumped::Failed,
        };
        any = true;
        let total = carry + n;
        // 2ch 分（8 バイト）ずつ区切る。
        let whole = total / 8 * 2;
        for (i, s) in samples[..whole].iter_mut().enumerate() {
            *s = f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
        }
        carry = total - whole * 4;
        bytes.copy_within(whole * 4..total, 0);
        let ok = match conv.as_mut() {
            Some(c) => c.push(&samples[..whole], &mut emit),
            None => emit(&samples[..whole]),
        };
        if !ok {
            break Pumped::Interrupted;
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

/// バッファを空にする（音を流す側に頼み、空になるまで少し待つ）。
fn flush(shared: &Shared) {
    let req = shared.flush_req.fetch_add(1, Ordering::AcqRel) + 1;
    for _ in 0..50 {
        if shared.flush_ack.load(Ordering::Acquire) >= req {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// 再生の記録に書くまでに聞く長さ（曲の半分か 30 秒の短いほう）。
fn counts_as_played(pos_ms: u64, len_ms: u64) -> bool {
    pos_ms >= (len_ms / 2).clamp(1, 30_000)
}

/// 画面に状態を送る（再生中は 0.25 秒ごと、止まっていれば変わったときだけ）。
/// 曲をしばらく聞いたら、再生の記録（自動プレイリストの「久しぶりの曲」に使う）に書く。
fn ticker(shared: Arc<Shared>, app: AppHandle) {
    let mut last: Option<PlayerView> = None;
    let mut saved: Option<(Option<String>, u64, f32, bool, Repeat, usize)> = None;
    let mut n: u64 = 0;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let v = shared.view();
        // 5 秒ごとに、変わっていれば前回の続きを書く（位置は 5 秒単位で見る）。
        n += 1;
        if n.is_multiple_of(20) {
            let len = shared.ctl.lock().unwrap().queue.in_order().len();
            let key = (
                v.id.clone(),
                v.pos_ms / 5000,
                v.volume,
                v.shuffle,
                v.repeat,
                len,
            );
            if saved.as_ref() != Some(&key) {
                save_resume(&shared);
                saved = Some(key);
            }
        }
        if let (Some(id), true) = (&v.id, v.playing)
            && counts_as_played(v.pos_ms, v.len_ms)
        {
            // 同じ曲でも、頭からもう一度聞いたら数える（位置が戻ったことで見分ける）。
            let mut rec = shared.recorded.lock().unwrap();
            let again = match rec.as_ref() {
                Some((rid, at)) => rid != id || v.pos_ms + 1000 < *at,
                None => true,
            };
            if again {
                crate::lists::record_play(&app, id);
            }
            *rec = Some((id.clone(), v.pos_ms));
        }
        if last.as_ref() != Some(&v) {
            let _ = app.emit("player", v.clone());
            last = Some(v);
        }
    }
}

// ---- 前回の続き ----

/// 次に起動したときに戻す再生の様子（設定と同じフォルダーの player.json）。
#[derive(Serialize, serde::Deserialize)]
struct Resume {
    queue: Queue,
    pos_ms: u64,
    volume: f32,
}

fn resume_path() -> PathBuf {
    mto_core::settings::Settings::default_path().with_file_name("player.json")
}

/// 今の再生の様子を書く。列が空なら消す。
fn save_resume(shared: &Shared) {
    let v = shared.view();
    let queue = shared.ctl.lock().unwrap().queue.clone();
    let path = resume_path();
    if queue.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let r = Resume {
        queue,
        pos_ms: v.pos_ms,
        volume: v.volume,
    };
    if let Ok(b) = serde_json::to_vec(&r) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, b).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// アプリを閉じる前に、前回の続きを書いておく。
pub fn save_now(player: &PlayerState) {
    if let Some(s) = player.get() {
        save_resume(&s);
    }
}

/// 起動したときに、前回の続き（列・曲・位置・音量・シャッフル・リピート）を一時停止のまま戻す。
#[tauri::command]
pub async fn player_restore(
    app: AppHandle,
    state: State<'_, AppState>,
    player: State<'_, PlayerState>,
) -> Res<Option<PlayerView>> {
    if let Some(s) = player.get()
        && !s.ctl.lock().unwrap().queue.is_empty()
    {
        return Ok(Some(s.view()));
    }
    let Some(r) = std::fs::read(resume_path())
        .ok()
        .and_then(|b| serde_json::from_slice::<Resume>(&b).ok())
    else {
        return Ok(None);
    };
    let order: Vec<String> = r.queue.in_order().into_iter().map(str::to_string).collect();
    let current = r.queue.current().map(str::to_string);
    let (shared, list) = prepare(&state, &player, &app, None, order.clone()).await?;
    {
        let mut ctl = shared.ctl.lock().unwrap();
        let found: std::collections::HashSet<&str> =
            list.iter().map(|(id, _)| id.as_str()).collect();
        let mut q = r.queue.clone();
        let pos = r.pos_ms;
        let all_there = order.iter().all(|id| found.contains(id.as_str()));
        if !all_there {
            // ライブラリから消えた曲があれば、残った曲を再生の順に並べ直す。
            let kept: Vec<String> = order
                .iter()
                .filter(|id| found.contains(id.as_str()))
                .cloned()
                .collect();
            let at = current
                .as_ref()
                .and_then(|c| kept.iter().position(|k| k == c))
                .unwrap_or(0);
            let repeat = q.repeat();
            q = Queue::new(seed());
            q.play(kept, at);
            q.set_repeat(repeat);
        }
        if q.is_empty() {
            return Ok(None);
        }
        let same = all_there || q.current().map(str::to_string) == current;
        ctl.tracks.extend(list);
        ctl.queue = q;
        ctl.auto_ids.clear();
        ctl.refill_autoplay();
        ctl.resume = Some(if same { pos } else { 0 });
    }
    let v = if r.volume.is_finite() {
        r.volume.clamp(0.0, 1.0)
    } else {
        1.0
    };
    shared.volume.store(v.to_bits(), Ordering::Relaxed);
    Ok(Some(shared.view()))
}

// ---- コマンド ----

impl PlayerState {
    /// 初めて使うときに、音の出口とスレッドを用意する。
    fn ensure(&self, app: &AppHandle) -> Res<Arc<Shared>> {
        let mut g = self.shared.lock().unwrap();
        if let Some(s) = g.as_ref() {
            return Ok(s.clone());
        }
        let playback = app.state::<AppState>().snapshot().playback;
        let shared = spawn_engine(&playback)?;
        let s = shared.clone();
        let a = app.clone();
        std::thread::Builder::new()
            .name("mto-player-tick".into())
            .spawn(move || ticker(s, a))
            .map_err(err)?;
        *g = Some(shared.clone());
        Ok(shared)
    }

    fn get(&self) -> Option<Arc<Shared>> {
        self.shared.lock().unwrap().clone()
    }
}

fn want(p: &PlaybackSettings) -> output::Want {
    output::Want {
        exclusive: p.exclusive,
        rate: p.upsample,
    }
}

/// 音の出口と、ほどくスレッドを用意する。
fn spawn_engine(playback: &PlaybackSettings) -> Res<Arc<Shared>> {
    let shared = Arc::new(Shared {
        ctl: Mutex::new(Ctl {
            queue: Queue::new(seed()),
            tracks: HashMap::new(),
            job: None,
            marks: Vec::new(),
            end_at: None,
            ffmpeg: None,
            autoplay: Vec::new(),
            auto_ids: Default::default(),
            lib: None,
            resume: None,
        }),
        wake: Condvar::new(),
        paused: AtomicBool::new(false),
        level: AtomicU32::new(1.0f32.to_bits()),
        consumed: AtomicU64::new(0),
        pushed: AtomicU64::new(0),
        generation: AtomicU64::new(0),
        flush_req: AtomicU64::new(0),
        flush_ack: AtomicU64::new(0),
        rate: AtomicU64::new(48_000),
        volume: AtomicU32::new(1.0f32.to_bits()),
        recorded: Mutex::new(None),
        out: Mutex::new(output::OutCtl {
            want: want(playback),
            ..Default::default()
        }),
        out_cv: Condvar::new(),
        exclusive_on: AtomicBool::new(false),
        best: AtomicBool::new(playback.best_quality),
    });
    let (prod, cons) = HeapRb::<f32>::new(BUFFER_SAMPLES).split();
    output::spawn(shared.clone(), cons)?;
    let s = shared.clone();
    std::thread::Builder::new()
        .name("mto-decode".into())
        .spawn(move || decoder_loop(s, prod))
        .map_err(err)?;
    Ok(shared)
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
}

fn info_of(t: &library::Track) -> TrackInfo {
    TrackInfo {
        path: t.path.clone(),
        len_ms: t.duration_ms,
        title: t.tags.title.clone().unwrap_or_else(|| t.stem()),
        artist: t
            .tags
            .artist
            .clone()
            .or_else(|| t.tags.album_artist.clone())
            .unwrap_or_default(),
        album_key: library::album_key(t),
        rate: t.sample_rate,
        codec: format!("{:?}", t.format).to_uppercase(),
        bits: t.bit_depth,
    }
}

/// アルバムなら曲順（ディスク・曲番号）に、曲の id なら渡された順に並べる。
fn resolve(
    lib: &Library,
    albums: &[library::AlbumInfo],
    album: Option<&str>,
    ids: &[String],
) -> Res<Vec<(String, TrackInfo)>> {
    let ts: Vec<&library::Track> = match album {
        Some(key) => {
            let a = albums.iter().find(|a| a.key == key).ok_or(mto_core::msg!(
                "アルバムが見つかりません",
                "Album not found"
            ))?;
            let mut ts: Vec<&library::Track> =
                a.track_indexes.iter().map(|&i| &lib.tracks[i]).collect();
            ts.sort_by_key(|t| {
                (
                    t.tags.disc.unwrap_or(1),
                    t.tags.track.unwrap_or(u32::MAX),
                    t.stem(),
                )
            });
            ts
        }
        None => {
            let by_id: HashMap<String, &library::Track> =
                lib.tracks.iter().map(|t| (rel_key(t), t)).collect();
            ids.iter().filter_map(|i| by_id.get(i).copied()).collect()
        }
    };
    if ts.is_empty() {
        return Err(mto_core::msg!("曲が見つかりません", "Song not found"));
    }
    Ok(ts.iter().map(|t| (rel_key(t), info_of(t))).collect())
}

/// 曲を探して、FFmpeg と音の出口を用意する。
async fn prepare(
    state: &AppState,
    player: &PlayerState,
    app: &AppHandle,
    album: Option<String>,
    ids: Vec<String>,
) -> Res<(Arc<Shared>, Vec<(String, TrackInfo)>)> {
    let (lib, albums) = ensure_library(state, false).await?;
    let lib2 = lib.clone();
    let settings = state.snapshot();
    let shared = player.ensure(app)?;
    let need_ffmpeg = shared.ctl.lock().unwrap().ffmpeg.is_none();
    let (list, ff) = blocking(move || {
        let list = resolve(&lib, &albums, album.as_deref(), &ids)?;
        let ff = if need_ffmpeg {
            Some(find_ffmpeg(&settings)?)
        } else {
            None
        };
        Ok((list, ff))
    })
    .await?;
    {
        let mut ctl = shared.ctl.lock().unwrap();
        if let Some(ff) = ff {
            ctl.ffmpeg = Some(ff);
        }
        ctl.lib = Some(lib2);
    }
    Ok((shared, list))
}

/// 列を置き換えて再生する。`start` は列の何番目から始めるか。
#[tauri::command]
pub async fn player_play(
    app: AppHandle,
    state: State<'_, AppState>,
    player: State<'_, PlayerState>,
    album: Option<String>,
    ids: Vec<String>,
    start: Option<usize>,
) -> Res<PlayerView> {
    let (shared, list) = prepare(&state, &player, &app, album, ids).await?;
    {
        let mut ctl = shared.ctl.lock().unwrap();
        let order: Vec<String> = list.iter().map(|(id, _)| id.clone()).collect();
        ctl.tracks.extend(list);
        ctl.queue.play(order, start.unwrap_or(0));
        ctl.auto_ids.clear();
        ctl.refill_autoplay();
        let id = ctl.queue.current().map(str::to_string);
        if let Some(id) = id {
            shared.start(&mut ctl, id, 0);
        }
    }
    Ok(shared.view())
}

/// 今の曲のあとに入れる。何も再生していなければ、それを再生する。
#[tauri::command]
pub async fn player_play_next(
    app: AppHandle,
    state: State<'_, AppState>,
    player: State<'_, PlayerState>,
    album: Option<String>,
    ids: Vec<String>,
) -> Res<PlayerView> {
    let (shared, list) = prepare(&state, &player, &app, album, ids).await?;
    {
        let mut ctl = shared.ctl.lock().unwrap();
        let order: Vec<String> = list.iter().map(|(id, _)| id.clone()).collect();
        ctl.tracks.extend(list);
        let c = shared.consumed.load(Ordering::Acquire);
        let ended = ctl.end_at.is_some_and(|e| c >= e);
        match shared.heard(&ctl) {
            // まだ何も鳴らしていない。
            None => {
                ctl.queue.play_next(order);
                ctl.refill_autoplay();
                if let Some(id) = ctl.queue.current().map(str::to_string) {
                    shared.start(&mut ctl, id, 0);
                }
            }
            // 最後まで鳴らし終えている。入れた曲から再生する。
            Some((m, _)) if ended => {
                ctl.queue.set_position(m.queue_pos);
                ctl.queue.play_next(order);
                ctl.refill_autoplay();
                if let Some(id) = ctl.queue.skip_forward().map(str::to_string) {
                    shared.start(&mut ctl, id, 0);
                }
            }
            // 鳴っている。先読みで進んだ位置を、聞こえている曲に戻してから入れる。
            // 次の曲をもうほどき始めていたら、下の resync で聞こえている曲の続きからほどき直す。
            Some((m, _)) => {
                ctl.queue.set_position(m.queue_pos);
                ctl.queue.play_next(order);
                ctl.refill_autoplay();
            }
        }
        if !ended {
            resync(&shared, &mut ctl);
        }
    }
    Ok(shared.view())
}

/// 再生と一時停止を切り替える。最後まで再生し終えていたら、今の曲の頭から。
#[tauri::command]
pub fn player_toggle(player: State<'_, PlayerState>) -> Res<Option<PlayerView>> {
    let Some(shared) = player.get() else {
        return Ok(None);
    };
    {
        let mut ctl = shared.ctl.lock().unwrap();
        let c = shared.consumed.load(Ordering::Acquire);
        if let Some(ms) = ctl.resume {
            // 前回の続きから鳴らし始める。
            if let Some(id) = ctl.queue.current().map(str::to_string) {
                shared.start(&mut ctl, id, ms);
            }
        } else if ctl.end_at.is_some_and(|e| c >= e) {
            let id = shared
                .heard(&ctl)
                .map(|(m, _)| m.id)
                .or_else(|| ctl.queue.current().map(str::to_string));
            if let Some(id) = id {
                shared.start(&mut ctl, id, 0);
            }
        } else {
            let p = shared.paused.load(Ordering::Relaxed);
            shared.paused.store(!p, Ordering::Relaxed);
        }
    }
    Ok(Some(shared.view()))
}

/// 次の曲。最後の曲でリピートがオフなら止める。
#[tauri::command]
pub fn player_next(player: State<'_, PlayerState>) -> Res<Option<PlayerView>> {
    let Some(shared) = player.get() else {
        return Ok(None);
    };
    {
        let mut ctl = shared.ctl.lock().unwrap();
        if let Some((m, _)) = shared.heard(&ctl) {
            ctl.queue.set_position(m.queue_pos);
        }
        let mut next = ctl.queue.skip_forward().map(str::to_string);
        if next.is_none() && ctl.take_autoplay() {
            next = ctl.queue.skip_forward().map(str::to_string);
        }
        match next {
            Some(id) => shared.start(&mut ctl, id, 0),
            None => shared.stop(&mut ctl),
        }
    }
    Ok(Some(shared.view()))
}

/// 前の曲。3秒より進んでいたら、今の曲の頭に戻す。
#[tauri::command]
pub fn player_prev(player: State<'_, PlayerState>) -> Res<Option<PlayerView>> {
    let Some(shared) = player.get() else {
        return Ok(None);
    };
    {
        let mut ctl = shared.ctl.lock().unwrap();
        let heard = shared.heard(&ctl);
        if let Some((m, pos)) = &heard {
            ctl.queue.set_position(m.queue_pos);
            if *pos > PREV_RESTARTS_AFTER_MS {
                shared.start(&mut ctl, m.id.clone(), 0);
                drop(ctl);
                return Ok(Some(shared.view()));
            }
        }
        if let Some(id) = ctl.queue.skip_back().map(str::to_string) {
            shared.start(&mut ctl, id, 0);
        }
    }
    Ok(Some(shared.view()))
}

/// 再生の設定を変えたとき。出口を開き直し、聞いていた曲を同じ位置から流し直す。
pub fn apply_playback(player: &PlayerState, p: &PlaybackSettings) {
    let Some(shared) = player.get() else {
        return;
    };
    let best_changed = shared.best.swap(p.best_quality, Ordering::Relaxed) != p.best_quality;
    let w = want(p);
    let reopen = shared.out.lock().unwrap().want != w;
    if !reopen && !best_changed {
        return;
    }
    let mut ctl = shared.ctl.lock().unwrap();
    let paused = shared.paused.load(Ordering::Relaxed);
    let heard = shared.heard(&ctl);
    let ended = ctl.end_at.is_some();
    shared.stop(&mut ctl);
    if reopen {
        let turn = {
            let mut o = shared.out.lock().unwrap();
            o.want = w;
            o.turn += 1;
            o.turn
        };
        shared.out_cv.notify_all();
        // 開き直すまで待つ（新しい周波数でほどき直すため）。
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut o = shared.out.lock().unwrap();
        while o.opened < turn && std::time::Instant::now() < deadline {
            o = shared
                .out_cv
                .wait_timeout(o, Duration::from_millis(100))
                .unwrap()
                .0;
        }
    }
    if let Some((m, pos)) = heard
        && !ended
    {
        ctl.queue.set_position(m.queue_pos);
        shared.start(&mut ctl, m.id, pos);
        shared.paused.store(paused, Ordering::Relaxed);
    }
}

/// 再生位置を変える。
#[tauri::command]
pub fn player_seek(player: State<'_, PlayerState>, ms: u64) -> Res<Option<PlayerView>> {
    let Some(shared) = player.get() else {
        return Ok(None);
    };
    {
        let mut ctl = shared.ctl.lock().unwrap();
        let paused = shared.paused.load(Ordering::Relaxed);
        if let Some((m, _)) = shared.heard(&ctl) {
            ctl.queue.set_position(m.queue_pos);
            let len = ctl.tracks.get(&m.id).map_or(0, |i| i.len_ms);
            shared.start(&mut ctl, m.id, ms.min(len.saturating_sub(500)));
            // 一時停止中に動かしたら、一時停止のまま。
            shared.paused.store(paused, Ordering::Relaxed);
        } else if ctl.resume.is_some() {
            // まだ鳴らしていない前回の続き：位置だけ動かす。
            let len = ctl
                .queue
                .current()
                .and_then(|id| ctl.tracks.get(id))
                .map_or(0, |i| i.len_ms);
            ctl.resume = Some(ms.min(len.saturating_sub(500)));
        }
    }
    Ok(Some(shared.view()))
}

#[tauri::command]
pub fn player_set_shuffle(player: State<'_, PlayerState>, on: bool) -> Res<Option<PlayerView>> {
    let Some(shared) = player.get() else {
        return Ok(None);
    };
    {
        let mut ctl = shared.ctl.lock().unwrap();
        // 先読みしていた次の曲を捨て、聞こえている曲に位置を戻してから混ぜる。
        resync(&shared, &mut ctl);
        ctl.queue.set_shuffle(on);
        // 混ぜると今の曲の並びの位置が変わるので、聞こえている曲の印も新しい位置に合わせる。
        let p = ctl.queue.position();
        let cur = ctl.queue.current().map(str::to_string);
        for m in ctl.marks.iter_mut() {
            if Some(&m.id) == cur.as_ref() {
                m.queue_pos = p;
            }
        }
    }
    Ok(Some(shared.view()))
}

#[tauri::command]
pub fn player_set_repeat(
    player: State<'_, PlayerState>,
    repeat: Repeat,
) -> Res<Option<PlayerView>> {
    let Some(shared) = player.get() else {
        return Ok(None);
    };
    {
        let mut ctl = shared.ctl.lock().unwrap();
        resync(&shared, &mut ctl);
        ctl.queue.set_repeat(repeat);
    }
    Ok(Some(shared.view()))
}

/// 順番の決まりを変えたとき、先読みしていた次の曲を捨てて、聞こえている曲の続きからほどき直す。
fn resync(shared: &Shared, ctl: &mut Ctl) {
    let c = shared.consumed.load(Ordering::Acquire);
    if ctl.end_at.is_some_and(|e| c >= e) {
        return;
    }
    if let Some((m, pos)) = shared.heard(ctl) {
        ctl.queue.set_position(m.queue_pos);
        if ctl.marks.last().is_some_and(|l| l.at > m.at) || ctl.end_at.is_some() {
            let paused = shared.paused.load(Ordering::Relaxed);
            shared.start(ctl, m.id, pos);
            shared.paused.store(paused, Ordering::Relaxed);
        }
    }
}

/// 音量を変える（0.0〜1.0）。
#[tauri::command]
pub fn player_set_volume(
    app: AppHandle,
    player: State<'_, PlayerState>,
    volume: f32,
) -> Res<PlayerView> {
    let shared = player.ensure(&app)?;
    let v = if volume.is_finite() {
        volume.clamp(0.0, 1.0)
    } else {
        1.0
    };
    shared.volume.store(v.to_bits(), Ordering::Relaxed);
    Ok(shared.view())
}

/// 一時停止する（ウィンドウを閉じたとき）。音は出口で短く絞ってから止まる。
pub fn pause(player: &PlayerState) {
    if let Some(shared) = player.get() {
        shared.paused.store(true, Ordering::Relaxed);
    }
}

/// 止める（列はそのまま。もう一度「再生」で今の曲の頭から）。
#[tauri::command]
pub fn player_stop(player: State<'_, PlayerState>) -> Res<Option<PlayerView>> {
    let Some(shared) = player.get() else {
        return Ok(None);
    };
    {
        let mut ctl = shared.ctl.lock().unwrap();
        if let Some((m, _)) = shared.heard(&ctl) {
            ctl.queue.set_position(m.queue_pos);
        }
        shared.stop(&mut ctl);
    }
    Ok(Some(shared.view()))
}

/// 削除する曲を鳴らしていれば止める（ファイルを開いたままにしない）。
pub fn release(player: &PlayerState, ids: &std::collections::HashSet<String>) {
    let Some(shared) = player.get() else {
        return;
    };
    let mut ctl = shared.ctl.lock().unwrap();
    let playing = shared
        .heard(&ctl)
        .map(|(m, _)| m.id.clone())
        .or_else(|| ctl.queue.current().map(str::to_string));
    let ahead = ctl.job.as_ref().map(|j| j.id.clone());
    if playing
        .iter()
        .chain(ahead.iter())
        .any(|id| ids.contains(id))
    {
        shared.stop(&mut ctl);
    }
}

/// 再生待ちの列の 1 曲。
#[derive(Serialize)]
pub struct QueueItem {
    id: String,
    title: String,
    artist: String,
    album_key: String,
    len_ms: u64,
    /// 「次に再生」で入れた曲か。
    next: bool,
    /// 自動再生で入った曲か。
    auto: bool,
}

/// 再生待ちの列（再生する順）と、今の曲が何番目か。
#[derive(Serialize)]
pub struct QueueView {
    items: Vec<QueueItem>,
    current: Option<usize>,
    /// 再生待ちが終わったあとに流す曲。
    autoplay: Vec<QueueItem>,
}

#[tauri::command]
pub fn player_queue(player: State<'_, PlayerState>) -> QueueView {
    let Some(shared) = player.get() else {
        return QueueView {
            items: Vec::new(),
            current: None,
            autoplay: Vec::new(),
        };
    };
    let ctl = shared.ctl.lock().unwrap();
    // 先読みで進んだ位置ではなく、聞こえている曲の位置。
    let current = shared
        .heard(&ctl)
        .map(|(m, _)| m.queue_pos)
        .or_else(|| (!ctl.queue.is_empty()).then(|| ctl.queue.position()));
    let items = ctl
        .queue
        .in_order()
        .into_iter()
        .enumerate()
        .map(|(p, id)| {
            let info = ctl.tracks.get(id);
            QueueItem {
                id: id.to_string(),
                title: info.map(|i| i.title.clone()).unwrap_or_default(),
                artist: info.map(|i| i.artist.clone()).unwrap_or_default(),
                album_key: info.map(|i| i.album_key.clone()).unwrap_or_default(),
                len_ms: info.map_or(0, |i| i.len_ms),
                next: ctl.queue.is_next(p),
                auto: !ctl.queue.is_next(p) && ctl.auto_ids.contains(id),
            }
        })
        .collect();
    let autoplay = ctl
        .autoplay
        .iter()
        .filter_map(|id| {
            let info = ctl.tracks.get(id)?;
            Some(QueueItem {
                id: id.clone(),
                title: info.title.clone(),
                artist: info.artist.clone(),
                album_key: info.album_key.clone(),
                len_ms: info.len_ms,
                next: false,
                auto: true,
            })
        })
        .collect();
    QueueView {
        items,
        current,
        autoplay,
    }
}

/// 今の状態（画面を開き直したとき用）。
#[tauri::command]
pub fn player_state(player: State<'_, PlayerState>) -> Option<PlayerView> {
    player.get().map(|s| s.view())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 実際に音を出して確かめる（スピーカーから音が出るので、ふだんは走らせない）。
    /// `MTO_PLAY_TEST` に FLAC などのファイルを2つ以上、`;` で区切って入れる。
    #[test]
    #[ignore]
    fn plays_seeks_and_moves_to_the_next_song() {
        let files = std::env::var("MTO_PLAY_TEST").expect("MTO_PLAY_TEST");
        let paths: Vec<PathBuf> = files.split(';').map(PathBuf::from).collect();
        let shared = spawn_engine(&PlaybackSettings::default()).unwrap();
        let rate = shared.rate.load(Ordering::Relaxed);
        eprintln!("出力 {rate} Hz");
        {
            let mut ctl = shared.ctl.lock().unwrap();
            ctl.ffmpeg = Some(Ffmpeg::find(None).unwrap());
            let mut ids = Vec::new();
            for (i, p) in paths.iter().enumerate() {
                let id = format!("t{i}");
                ctl.tracks.insert(
                    id.clone(),
                    TrackInfo {
                        path: p.clone(),
                        len_ms: 600_000,
                        title: id.clone(),
                        artist: String::new(),
                        album_key: String::new(),
                        rate: Some(44_100),
                        codec: "FLAC".into(),
                        bits: Some(16),
                    },
                );
                ids.push(id);
            }
            ctl.queue.play(ids, 0);
            shared.start(&mut ctl, "t0".into(), 0);
        }
        let show = |label: &str| {
            let v = shared.view();
            eprintln!("{label}: {:?} {} ms playing={}", v.id, v.pos_ms, v.playing);
            v
        };
        std::thread::sleep(Duration::from_millis(1500));
        let v = show("1.5 秒後");
        assert_eq!(v.id.as_deref(), Some("t0"));
        assert!(v.playing && (800..2200).contains(&v.pos_ms), "{}", v.pos_ms);

        // 一時停止すると位置が止まる。
        shared.paused.store(true, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(100));
        let a = show("一時停止").pos_ms;
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(show("一時停止 0.5 秒後").pos_ms, a);
        shared.paused.store(false, Ordering::Relaxed);

        // 60 秒へ移る。
        {
            let mut ctl = shared.ctl.lock().unwrap();
            shared.start(&mut ctl, "t0".into(), 60_000);
        }
        std::thread::sleep(Duration::from_millis(1000));
        let v = show("60 秒へ移って 1 秒後");
        assert!((60_300..61_800).contains(&v.pos_ms), "{}", v.pos_ms);

        // 次の曲へ。
        {
            let mut ctl = shared.ctl.lock().unwrap();
            let id = ctl.queue.skip_forward().unwrap().to_string();
            shared.start(&mut ctl, id, 0);
        }
        std::thread::sleep(Duration::from_millis(1000));
        let v = show("次の曲");
        assert_eq!(v.id.as_deref(), Some("t1"));
        assert!(v.pos_ms < 1800, "{}", v.pos_ms);

        // 曲の終わりまで 1 秒の所から流し、切れ目なく次へ進むか（最後の曲なら止まる）。
        {
            let mut ctl = shared.ctl.lock().unwrap();
            ctl.queue.set_position(0);
            shared.start(&mut ctl, "t0".into(), 0);
        }
        std::thread::sleep(Duration::from_millis(300));
        {
            let mut ctl = shared.ctl.lock().unwrap();
            ctl.queue.set_position(0);
            // 本当の長さが分からないので、FFmpeg に曲の後ろ 1 秒から始めさせる代わりに、
            // 0.3 秒鳴らしたあとで止める動きだけを見る。
            shared.stop(&mut ctl);
        }
        std::thread::sleep(Duration::from_millis(300));
        let v = show("止めた");
        assert!(!v.playing);
    }

    /// 曲が終わったら切れ目なく次の曲へ進み、最後の曲のあとで止まるか（短い音を作って鳴らす）。
    #[test]
    #[ignore]
    fn continues_into_the_next_song_and_stops_after_the_last() {
        let ff = Ffmpeg::find(None).unwrap();
        let dir = std::env::temp_dir().join("mto-play-test");
        std::fs::create_dir_all(&dir).unwrap();
        let mut paths = Vec::new();
        for (i, hz) in [440, 660].iter().enumerate() {
            let p = dir.join(format!("tone{i}.flac"));
            let ok = std::process::Command::new(&ff.path)
                .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
                .arg(format!("sine=frequency={hz}:duration=1.5"))
                .args(["-af", "volume=0.1"])
                .arg(&p)
                .status()
                .unwrap()
                .success();
            assert!(ok);
            paths.push(p);
        }
        let shared = spawn_engine(&PlaybackSettings::default()).unwrap();
        {
            let mut ctl = shared.ctl.lock().unwrap();
            ctl.ffmpeg = Some(ff);
            for (i, p) in paths.iter().enumerate() {
                ctl.tracks.insert(
                    format!("t{i}"),
                    TrackInfo {
                        path: p.clone(),
                        len_ms: 1500,
                        title: String::new(),
                        artist: String::new(),
                        album_key: String::new(),
                        rate: Some(44_100),
                        codec: "FLAC".into(),
                        bits: Some(16),
                    },
                );
            }
            ctl.queue.play(vec!["t0".into(), "t1".into()], 0);
            shared.start(&mut ctl, "t0".into(), 0);
        }
        std::thread::sleep(Duration::from_millis(2200));
        let v = shared.view();
        eprintln!("2.2 秒後: {:?} {} ms", v.id, v.pos_ms);
        assert_eq!(v.id.as_deref(), Some("t1"));
        assert!((400..1100).contains(&v.pos_ms), "{}", v.pos_ms);
        std::thread::sleep(Duration::from_millis(1500));
        let v = shared.view();
        eprintln!("3.7 秒後: {:?} {} ms playing={}", v.id, v.pos_ms, v.playing);
        assert!(!v.playing);
        assert_eq!(v.pos_ms, 1500);
    }
}

/// 再生待ちから外す（`index` は再生する順の何番目か）。今の曲は外せない。
#[tauri::command]
pub fn player_queue_remove(player: State<'_, PlayerState>, index: usize) -> QueueView {
    if let Some(shared) = player.get() {
        let mut ctl = shared.ctl.lock().unwrap();
        resync(&shared, &mut ctl);
        ctl.queue.remove(index);
    }
    player_queue(player)
}

/// 再生待ちの曲へ移って、頭から流す（`index` は再生する順の何番目か）。
#[tauri::command]
pub fn player_queue_jump(player: State<'_, PlayerState>, index: usize) -> Option<PlayerView> {
    let shared = player.get()?;
    {
        let mut ctl = shared.ctl.lock().unwrap();
        resync(&shared, &mut ctl);
        if index >= ctl.queue.in_order().len() {
            return Some(shared.view());
        }
        ctl.queue.set_position(index);
        if let Some(id) = ctl.queue.current().map(str::to_string) {
            shared.start(&mut ctl, id, 0);
        }
    }
    Some(shared.view())
}

/// 自動再生でこれから流す曲を押したとき：その曲を列の最後に移して流す。
#[tauri::command]
pub fn player_autoplay_jump(player: State<'_, PlayerState>, index: usize) -> Option<PlayerView> {
    let shared = player.get()?;
    {
        let mut ctl = shared.ctl.lock().unwrap();
        resync(&shared, &mut ctl);
        if index >= ctl.autoplay.len() {
            return Some(shared.view());
        }
        let id = ctl.autoplay.remove(index);
        ctl.auto_ids.insert(id.clone());
        ctl.queue.append(vec![id]);
        let last = ctl.queue.in_order().len() - 1;
        ctl.queue.set_position(last);
        if let Some(id) = ctl.queue.current().map(str::to_string) {
            shared.start(&mut ctl, id, 0);
        }
    }
    Some(shared.view())
}

/// 再生待ちの曲を動かす（今の曲より後ろの間だけ）。
#[tauri::command]
pub fn player_queue_move(player: State<'_, PlayerState>, from: usize, to: usize) -> QueueView {
    if let Some(shared) = player.get() {
        let mut ctl = shared.ctl.lock().unwrap();
        resync(&shared, &mut ctl);
        ctl.queue.move_item(from, to);
    }
    player_queue(player)
}
