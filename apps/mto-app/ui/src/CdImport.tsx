// CD の取り込み。左に大きなジャケットと盤の情報・進み具合・操作、右に曲の一覧。
// 連続取り込みをオンにすると、取り込みが終わるたびにトレーを開き、閉じると次の盤を取り込む。
// 見つからない盤も止めずに取り込み（要確認）、取り込み済みの盤は飛ばして取り出す。
// 読めない曲は、連続取り込みのときは 3 回読んで飛ばし、そうでなければ「もう一度読む / 飛ばす」を出す。
// デザイン案の NewCdImport / NewCdBatch / NewCdStates / NewCdReadError の板と同じ。
import { useEffect, useRef, useState } from "react";
import { api, isCddb, osNotify, type DiscView, type RipEvent } from "./api";
import { count, duration, lengthText } from "./format";
import { Button, Check, Dialog, Field, Icon, Message, Select, Switch, ttlClass } from "./ui";
import { t } from "./text";

type RowState = "done" | "reading" | "waiting" | "error";

/** 画面を離れているあいだ、右下のポップに出す様子。 */
export type CdStatus =
  | { kind: "running"; drive: string; release: string | null; title: string | null; done: number; total: number; pct: number; minLeft: number | null; canceling: boolean }
  /** 読めない曲で止まった（連続取り込みでないとき）。 */
  | { kind: "paused"; track: number }
  /** 連続取り込みで、次の盤を待っている。 */
  | { kind: "waiting" };

/** ポップから画面の操作を呼ぶ。 */
export interface CdCtl {
  cancel: () => void;
  finishBatch: () => void;
}

/** 1枚を取り込み終えたとき。 */
export interface CdFinished {
  title: string | null;
  tracks: number;
  review: boolean;
}

interface Run {
  order: number[];
  rows: Record<number, RowState>;
  ratio: number;
  current: number | null;
  /** 曲ごとの読み取りエラーの回数。 */
  tries: Record<number, number>;
  /** 読み終えた曲の長さ（秒）。残り時間の見積もりに使う。 */
  doneSecs: number;
  marks: Mark[];
  canceling: boolean;
  ended: boolean;
  /** 読めずに止まった曲と、残りの曲（連続取り込みでないとき）。 */
  paused: { track: number; rest: number[] } | null;
  error: string | null;
}

/** 今日取り込んだ CD。 */
interface TodayItem {
  id: string;
  release: string | null;
  title: string | null;
  artist: string | null;
  tracks: number;
  secs: number;
  state: "done" | "review" | "skipped";
}

const POLL_MS = 3000;
const MARK_MS = 10_000;
const MAX_TRIES = 3;
const TODAY_KEY = "mto.cdToday";
const CONT_KEY = "mto.cdContinuous";

interface Mark {
  t: number;
  done: number;
}

function addMark(marks: Mark[], done: number): Mark[] {
  const now = Date.now();
  const last = marks[marks.length - 1];
  if (last && now - last.t < MARK_MS) return marks;
  return [...marks, { t: now, done }].slice(-2);
}

const dayKey = () => new Date().toDateString();
function loadToday(): TodayItem[] {
  try {
    const v = JSON.parse(localStorage.getItem(TODAY_KEY) ?? "null") as { day: string; items: TodayItem[] } | null;
    return v && v.day === dayKey() ? v.items : [];
  } catch {
    return [];
  }
}

export function CdImport(props: {
  drive: string;
  product: string;
  hasLibrary: boolean;
  lookup: boolean;
  /** 設定されている CDDB サーバーの URL（未設定なら null）。 */
  cddbUrl: string | null;
  onSaveCddbUrl: (url: string | null) => Promise<void>;
  /** 連続取り込みで、取り込み済みの CD ももう一度取り込む。 */
  reimport: boolean;
  onImported: () => void;
  /** 要確認の CD を確かめる（増えた曲の確認を開く）。 */
  onReview: () => void;
  onClose: () => void;
  onStatus: (s: CdStatus | null) => void;
  onFinished: (f: CdFinished) => void;
  ctl: React.MutableRefObject<CdCtl | null>;
}) {
  const [disc, setDisc] = useState<DiscView | null>(null);
  const [release, setRelease] = useState<string | null>(null);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [covers, setCovers] = useState<Record<string, string | null>>({});
  const [run, setRun] = useState<Run | null>(null);
  const [trayOpen, setTrayOpen] = useState<boolean | null>(null);
  const [continuous, setContinuousState] = useState(() => localStorage.getItem(CONT_KEY) === "1");
  const [today, setToday] = useState<TodayItem[]>(loadToday);
  /** 連続取り込みを始めたときの「今日」の数。終えたときの集計はここから。 */
  const [batchFrom, setBatchFrom] = useState(() => loadToday().length);
  const [finished, setFinished] = useState(false);
  /** 取り込み済みで飛ばした直後の盤。次の盤が入るまで左に出す。 */
  const [lastSkip, setLastSkip] = useState<TodayItem | null>(null);
  const handled = useRef(new Set<string>());
  /** 「もう一度取り込む」を押した盤。次に入ったとき、もうある曲も書き直す。 */
  const againRef = useRef<string | null>(null);
  /** 見つからない CD を名前で探す（null なら欄を閉じている）。 */
  const [query, setQuery] = useState<string | null>(null);
  const [searching, setSearching] = useState(false);
  /** MusicBrainz で見つからないときに開く、CDDB サーバーの確認・設定ダイアログ。 */
  const [cddbOpen, setCddbOpen] = useState(false);
  const [cddbDraft, setCddbDraft] = useState("");
  const [cddbSaving, setCddbSaving] = useState(false);
  const [cddbErr, setCddbErr] = useState<string | null>(null);
  const openCddb = () => {
    setCddbDraft(props.cddbUrl ?? "");
    setCddbErr(null);
    setCddbOpen(true);
  };
  const saveCddb = async () => {
    setCddbSaving(true);
    setCddbErr(null);
    try {
      await props.onSaveCddbUrl(cddbDraft.trim() || null);
      setCddbOpen(false);
      const d = await api.cdInfo(props.drive);
      setDisc(d);
      if (d.state === "ready") {
        setRelease(d.releases[0]?.release_id ?? null);
      }
    } catch (e) {
      setCddbErr(String(e));
    } finally {
      setCddbSaving(false);
    }
  };
  const discId = disc?.state === "ready" ? disc.disc_id : null;
  const running = !!run && !run.ended;
  const runningRef = useRef(false);
  runningRef.current = running;
  const contRef = useRef(continuous);
  contRef.current = continuous;

  const setContinuous = (v: boolean) => {
    localStorage.setItem(CONT_KEY, v ? "1" : "0");
    setContinuousState(v);
    if (v) {
      setBatchFrom(today.length);
      setFinished(false);
    }
  };
  const addToday = (item: TodayItem) =>
    setToday((list) => {
      const next = [...list.filter((x) => x.id !== item.id), item];
      localStorage.setItem(TODAY_KEY, JSON.stringify({ day: dayKey(), items: next }));
      return next;
    });

  // 連続取り込みで1枚終わるたび、アプリが前に出ていなければ Windows の通知で知らせる。
  const notified = useRef(today.length);
  useEffect(() => {
    if (today.length <= notified.current) {
      notified.current = today.length;
      return;
    }
    notified.current = today.length;
    if (!continuous) return;
    const review = today.filter((x) => x.state === "review").length;
    osNotify("cd", t.ntCd(count(today.length)), review > 0 ? t.ntCdReview(count(review)) : "", review > 0 ? [{ id: "check", label: t.ntCheck }] : []);
  }, [today]); // eslint-disable-line react-hooks/exhaustive-deps

  // 盤の様子。取り込み中は読みに行かない。
  useEffect(() => {
    let alive = true;
    const look = async () => {
      if (runningRef.current) return;
      try {
        const open = await api.cdTray(props.drive);
        if (alive) setTrayOpen(open);
        const d = await api.cdInfo(props.drive);
        if (alive) setDisc(d);
      } catch (e) {
        console.error(e);
      }
    };
    void look();
    const h = window.setInterval(() => void look(), POLL_MS);
    return () => {
      alive = false;
      window.clearInterval(h);
    };
  }, [props.drive]);

  const covered = (id: string | null) => {
    if (!id || id in covers) return;
    setCovers((c) => ({ ...c, [id]: null }));
    api.cdCover(id).then((url) => setCovers((c) => ({ ...c, [id]: url })), () => undefined);
  };
  useEffect(() => covered(release), [release]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => today.forEach((x) => covered(x.release)), [today]); // eslint-disable-line react-hooks/exhaustive-deps

  const eject = async () => {
    try {
      setTrayOpen(await api.cdToggleTray(props.drive));
      setDisc({ state: "no-disc" });
    } catch (e) {
      console.error(e);
    }
  };

  const secsOf = (n: number) => (disc?.state === "ready" ? disc.tracks.find((x) => x.number === n)?.seconds ?? 0 : 0);

  /** 曲を順に取り込む。読めない曲は、auto のときは 3 回まで読み直して飛ばす。 */
  const ripLoop = async (order: number[], relId: string | null, auto: boolean, tries0: Record<number, number> = {}, again = false) => {
    if (order.length === 0) return;
    const rows: Record<number, RowState> = {};
    for (const n of order) rows[n] = "waiting";
    // 読めずに止まったところから続けるときは、進み具合を最初の曲の並びで数え続ける。
    setRun((prev) => ({
      order: prev && (!prev.ended || prev.paused) ? prev.order : order,
      rows: { ...(prev?.rows ?? {}), ...rows },
      ratio: 0,
      current: null,
      tries: { ...tries0 },
      doneSecs: prev?.paused ? prev.doneSecs : 0,
      marks: [{ t: Date.now(), done: prev?.paused ? prev.doneSecs : 0 }],
      canceling: false,
      ended: false,
      paused: null,
      error: null,
    }));
    const un = await api.onRip((e: RipEvent) => {
      setRun((r) => {
        if (!r) return r;
        switch (e.kind) {
          case "track":
            return { ...r, current: e.number, ratio: 0, rows: { ...r.rows, [e.number]: "reading" } };
          case "progress": {
            const done = r.doneSecs + (r.current ? secsOf(r.current) * e.ratio : 0);
            return { ...r, ratio: e.ratio, marks: addMark(r.marks, done) };
          }
          case "done": {
            const doneSecs = r.doneSecs + (e.existed ? 0 : secsOf(e.number));
            return { ...r, current: null, ratio: 0, doneSecs, marks: addMark(r.marks, doneSecs), rows: { ...r.rows, [e.number]: "done" } };
          }
        }
      });
    });
    const tries = { ...tries0 };
    const skipped: number[] = [];
    let queue = [...order];
    let cancelled = false;
    try {
      while (queue.length > 0) {
        const o = await api.cdRip(props.drive, relId, queue, again);
        if (o.done.length > 0) props.onImported();
        queue = queue.filter((n) => !o.done.includes(n));
        if (o.cancelled) {
          cancelled = true;
          break;
        }
        if (!o.unreadable) break;
        const n = o.unreadable.track;
        tries[n] = (tries[n] ?? 0) + 1;
        setRun((r) => (r ? { ...r, current: null, tries: { ...tries }, rows: { ...r.rows, [n]: "error" } } : r));
        if (!auto) {
          setRun((r) => (r ? { ...r, ended: true, paused: { track: n, rest: queue } } : r));
          return;
        }
        if (tries[n] >= MAX_TRIES) {
          skipped.push(n);
          queue = queue.filter((x) => x !== n);
        }
      }
      setRun((r) => (r ? { ...r, current: null, ended: true } : r));
    } catch (e) {
      setRun((r) => (r ? { ...r, current: null, ended: true, error: String(e) } : r));
      return;
    } finally {
      un();
    }
    if (cancelled) {
      if (contRef.current) void eject();
      return;
    }
    // 1枚を取り込み終えた。今日の一覧に足し、連続取り込みならトレーを開く。
    if (disc?.state === "ready") {
      const rel = disc.releases.find((r) => r.release_id === relId) ?? null;
      const tracks = order.length - skipped.length;
      const review = !rel || isCddb(rel.release_id) || skipped.length > 0;
      props.onFinished({ title: rel?.title ?? null, tracks, review });
      addToday({
        id: disc.disc_id,
        release: relId,
        title: rel?.title ?? null,
        artist: rel?.artist ?? null,
        tracks: order.length - skipped.length,
        secs: order.filter((n) => !skipped.includes(n)).reduce((s, n) => s + secsOf(n), 0),
        state: review ? "review" : "done",
      });
    }
    if (contRef.current) void eject();
  };

  // 盤が替わったら、候補の先頭（Disc ID が一致したもの）を選び、全曲にチェックを入れる。
  // 連続取り込みなら、そのまま取り込む（取り込み済みなら飛ばして取り出す）。
  useEffect(() => {
    if (!disc || disc.state !== "ready") {
      if (!runningRef.current) setRun(null);
      return;
    }
    const rel = disc.releases[0] ?? null;
    setRelease(rel?.release_id ?? null);
    setPicked(new Set(disc.tracks.map((x) => x.number)));
    setRun(null);
    setLastSkip(null);
    setFinished(false);
    if (continuous) autoStart(disc, rel?.release_id ?? null);
  }, [discId]); // eslint-disable-line react-hooks/exhaustive-deps

  const autoStart = (d: DiscView, relId: string | null) => {
    if (d.state !== "ready") return;
    const force = againRef.current === d.disc_id;
    if (handled.current.has(d.disc_id) && !force) return;
    handled.current.add(d.disc_id);
    againRef.current = null;
    const rel = d.releases.find((r) => r.release_id === relId) ?? null;
    const existing = new Set(rel ? rel.existing : d.unknown_existing);
    const all = d.tracks.map((x) => x.number);
    const order = all.filter((n) => !existing.has(n));
    if (order.length === 0 && (force || props.reimport)) {
      void ripLoop(all, relId, true, {}, true);
      return;
    }
    if (order.length === 0) {
      const item: TodayItem = { id: d.disc_id, release: relId, title: rel?.title ?? null, artist: rel?.artist ?? null, tracks: d.tracks.length, secs: d.total_seconds, state: "skipped" };
      addToday(item);
      setLastSkip(item);
      void eject();
      return;
    }
    void ripLoop(order, relId, true);
  };

  // 連続取り込みをオンにしたとき：入っている盤を取り込む。盤がなければトレーを開く。
  useEffect(() => {
    if (!continuous || running || !disc) return;
    if (disc.state === "ready") autoStart(disc, release);
    else if (trayOpen === false) void eject();
  }, [continuous]); // eslint-disable-line react-hooks/exhaustive-deps

  /** 進み具合：済んだ曲の数・割合・残りの分。 */
  const progressOf = (r: Run) => {
    const doneN = r.order.filter((n) => r.rows[n] === "done").length;
    const total = r.order.reduce((a, n) => a + secsOf(n), 0);
    const done = r.doneSecs + (r.current ? secsOf(r.current) * r.ratio : 0);
    const pct = total > 0 ? Math.min(100, (done / total) * 100) : 0;
    let minLeft: number | null = null;
    const from = r.marks.length === 2 ? r.marks[0] : null;
    if (!r.ended && from && from.done > 0 && done > from.done) {
      const rate = (done - from.done) / ((Date.now() - from.t) / 1000);
      minLeft = Math.max(1, Math.ceil((total - done) / rate / 60));
    }
    return { doneN, pct, minLeft };
  };

  const cancel = () => {
    setRun((r) => (r ? { ...r, canceling: true } : r));
    void api.cdCancel();
  };
  const finishBatch = () => {
    setContinuous(false);
    if (today.length - batchFrom > 0) setFinished(true);
  };
  props.ctl.current = { cancel, finishBatch };

  // 画面を離れても取り込みは続く。そのあいだの様子を知らせる。
  let status: CdStatus | null = null;
  if (running && run) {
    const p = progressOf(run);
    const relNow = disc?.state === "ready" ? disc.releases.find((r) => r.release_id === release) : undefined;
    status = { kind: "running", drive: props.drive, release: relNow?.release_id ?? null, title: relNow?.title ?? null, done: p.doneN, total: run.order.length, pct: Math.floor(p.pct), minLeft: p.minLeft, canceling: run.canceling };
  } else if (run?.paused) {
    status = { kind: "paused", track: run.paused.track };
  } else if (continuous && !finished) {
    status = { kind: "waiting" };
  }
  const statusKey = JSON.stringify(status);
  useEffect(() => props.onStatus(status), [statusKey]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => props.onStatus(null), []); // eslint-disable-line react-hooks/exhaustive-deps

  // ---- 表示 ----
  const sw = <span className="sw3">{t.continuousImport}<Switch checked={continuous} label={t.continuousImport} stateText={[t.on, t.off]} onChange={setContinuous} /></span>;
  const cap = <span className="t-cap">{t.cdCap(props.drive)}</span>;
  const batch = today.slice(batchFrom);
  const todayStrip = (cur: boolean) => (
    <div className="tday" aria-label={t.todayCds}>
      <span className="lb tnum">{t.todayN(count(today.length + (cur ? 1 : 0)))}</span>
      {today.map((x) => {
        const c = x.release ? covers[x.release] : null;
        return (
          <i key={x.id} className={[x.state === "skipped" ? "skip" : "", !c ? "unk ph" : ""].join(" ")} title={x.title ?? t.unknownAlbum} style={c ? { backgroundImage: `url(${c})` } : undefined}>
            {x.state === "review" && <b />}
          </i>
        );
      })}
      {cur && <i className={release && covers[release] ? "cur" : "cur unk ph"} style={release && covers[release] ? { backgroundImage: `url(${covers[release]})` } : undefined} />}
      <span className="pend" />
      <span className="pend" />
    </div>
  );
  const todayList = today.length > 0 && (
    <section className="tc" aria-label={t.todayCds}>
      <div className="tch">
        <h2>{t.today}</h2>
        <span className="t-sub tnum">{t.albumsN2(count(today.length))}</span>
      </div>
      <div className="dl2">
        {[...today].reverse().map((x) => {
          const c = x.release ? covers[x.release] : null;
          return (
            <div key={x.id} className={x.state === "skipped" ? "skip" : ""}>
              <i className={c ? "" : "ph"} style={c ? { backgroundImage: `url(${c})` } : undefined} />
              <span style={{ minWidth: 0 }}>
                <span className="t">{x.title ?? t.unknownAlbum}</span>
                <span className="a tnum">{x.state === "skipped" ? x.artist ?? "" : [x.artist, t.cdSongs(x.tracks)].filter(Boolean).join(" · ")}</span>
              </span>
              <span className="s">
                {x.state === "done" ? <Icon name="check" size={18} label={t.done} /> : x.state === "review" ? <><span className="mk" />{t.needsReview}</> : t.alreadyImported}
              </span>
            </div>
          );
        })}
      </div>
    </section>
  );
  const page = (hero: React.ReactNode, right: React.ReactNode) => (
    <div className="pg cdp">
      <div className="hero">{hero}</div>
      <div className="rcol">{right}</div>
    </div>
  );

  // 連続取り込みを終えたとき
  if (finished) {
    const done = batch.filter((x) => x.state !== "skipped");
    const review = batch.filter((x) => x.state === "review").length;
    const four = done.slice(-4).map((x) => (x.release ? covers[x.release] : null));
    return page(
      <>
        <div className="big mx4">{[0, 1, 2, 3].map((i) => <i key={i} style={four[i] ? { backgroundImage: `url(${four[i]})` } : undefined} />)}</div>
        <div>
          {cap}
          <div className="ttl">{t.batchDone(count(done.length))}</div>
          <span className="t-sub tnum sub1">{t.batchSummary(count(done.reduce((s, x) => s + x.tracks, 0)), lengthText(done.reduce((s, x) => s + x.secs, 0) * 1000), review)}</span>
          <div className="row2">
            {review > 0 && <Button kind="primary" className="w1" onClick={props.onReview}>{t.review}</Button>}
            <Button kind={review > 0 ? "text" : "primary"} className={review > 0 ? undefined : "w1"} onClick={props.onClose}>{t.close}</Button>
            {sw}
          </div>
        </div>
      </>,
      todayList,
    );
  }

  // 盤がない・トレーが開いている
  if (!disc || disc.state !== "ready") {
    const skip = lastSkip;
    const c = skip?.release ? covers[skip.release] : null;
    const head = !disc ? t.readingCd : disc.state === "no-audio" ? t.noAudio : continuous ? t.insertNextCd : t.insertCd;
    return page(
      skip ? (
        <>
          <div className={c ? "big" : "big ph dsk"} style={c ? { backgroundImage: `url(${c})`, opacity: 0.5 } : { opacity: 0.5 }} />
          <div>
            {cap}
            <div className={ttlClass(skip.title ?? t.unknownAlbum)}>{skip.title ?? t.unknownAlbum}</div>
            {skip.artist && <div className="art">{skip.artist}</div>}
            <span className="t-sub sub1">{t.importedEjected}</span>
            <div className="row2">
              <button
                type="button"
                className="c-btn text"
                onClick={() => {
                  againRef.current = skip.id;
                  setLastSkip(null);
                  // トレーを閉じると、同じ盤を読み直して取り込む。
                  void api.cdToggleTray(props.drive).then(setTrayOpen, console.error);
                }}
              >
                {t.importAgain}
              </button>
              {sw}
            </div>
          </div>
        </>
      ) : (
        <>
          <div className="big ph dsk">
            <Icon name={trayOpen ? "eject" : disc?.state === "no-audio" ? "error" : "album"} size={56} />
          </div>
          <div>
            {cap}
            <div className="ttl">{head}</div>
            <div className="row2">
              {continuous && (
                <Button className="w1" onClick={finishBatch}>{t.finishBatch}</Button>
              )}
              {!continuous && disc?.state === "no-audio" && !trayOpen && (
                <Button className="w1" onClick={() => void api.cdToggleTray(props.drive).then(setTrayOpen, console.error)}>{t.cdEject}</Button>
              )}
              {sw}
            </div>
          </div>
        </>
      ),
      todayList,
    );
  }

  // 盤が入っている
  const rel = disc.releases.find((r) => r.release_id === release) ?? null;
  const existing = new Set(rel ? rel.existing : disc.unknown_existing);
  const exact = disc.releases.some((r) => r.exact);
  const year = rel?.date?.slice(0, 4);
  const meta = [year, t.cdSongs(disc.tracks.length), t.cdMinutes(Math.round(disc.total_seconds / 60))].filter(Boolean) as string[];
  const allDone = disc.tracks.every((x) => existing.has(x.number) || run?.rows[x.number] === "done");
  const todo = disc.tracks.map((x) => x.number).filter((n) => picked.has(n) && !existing.has(n) && run?.rows[n] !== "done");
  const paused = run?.paused ?? null;
  const cover = release ? covers[release] : null;

  const { doneN, pct, minLeft } = run ? progressOf(run) : { doneN: 0, pct: 0, minLeft: null };

  const titleOf = (n: number) => rel?.tracks.find((x) => x.number === n)?.title ?? t.trackN(n);
  const stateOf = (n: number): RowState | null => run?.rows[n] ?? (existing.has(n) ? "done" : null);

  return page(
    <>
      <div className={cover ? "big" : "big ph dsk"} style={cover ? { backgroundImage: `url(${cover})` } : undefined}>
        {!cover && <Icon name="album" size={56} />}
      </div>
      <div>
        {cap}
        <div className={ttlClass(rel?.title ?? t.unknownAlbum)}>{rel?.title ?? t.unknownAlbum}</div>
        {rel && <div className="art">{rel.artist}</div>}
        <span className="t-sub tnum sub1">
          {(!rel || isCddb(rel.release_id)) && <><span className="mk" />{t.needsReview} · </>}
          {t.cdMeta(meta)}
        </span>
        {disc.releases.length > 1 && !running && (
          <div style={{ marginTop: 10 }}>
            <Select<string>
              width="w2"
              menuWidth="w3"
              value={release ?? ""}
              label={t.whichRelease}
              title={t.whichRelease}
              options={disc.releases.map((r) => [r.release_id, r.disc_total > 1 ? `${r.title}（${r.disc_number}/${r.disc_total}）` : r.title])}
              subs={Object.fromEntries(disc.releases.map((r) => [r.release_id, isCddb(r.release_id) ? (r.exact ? t.cddbExact : t.cddbSimilar) : (r.exact ? t.exactMatch : t.similarLength)]))}
              onChange={setRelease}
            />
          </div>
        )}
        {disc.releases.length > 0 && !exact && <span className="t-sub sub1">{t.noExactMatch}</span>}
        {rel && isCddb(rel.release_id) && exact && <span className="t-sub sub1">{t.cddbCheck}</span>}
        {disc.lookup_error && <span className="t-sub sub1 err" title={disc.lookup_error}>{disc.lookup_error.includes("CDDB") ? disc.lookup_error.split(": ")[0] : t.mbOffline}</span>}
        {/* CDDB の候補は別の CD のことがあるので、探し直せるようにしておく。 */}
        {(!rel || isCddb(rel.release_id)) && !running && (
          <div className="cds">
            {query === null ? (
              <div className="h8" style={{ flexWrap: "wrap" }}>
                <button type="button" className="c-btn text" onClick={() => setQuery("")}>{t.searchMore}</button>
                <button type="button" className="c-btn text" onClick={openCddb}>{props.cddbUrl ? t.cdCddbChange : t.cdCddbUse}</button>
              </div>
            ) : (
              <label className="c-field">
              <Icon name="search" size={20} />
              <input
                autoFocus
                value={query}
                disabled={searching}
                aria-label={t.searchMore}
                placeholder={t.searchMore}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={async (e) => {
                  if (e.key === "Escape") setQuery(null);
                  if (e.key !== "Enter" || e.nativeEvent.isComposing || !query.trim()) return;
                  setSearching(true);
                  try {
                    const ids = await api.cdSearch(props.drive, query.trim());
                    setDisc(await api.cdInfo(props.drive));
                    if (ids[0]) {
                      setRelease(ids[0]);
                      setQuery(null);
                    }
                  } catch (err) {
                    console.error(err);
                  } finally {
                    setSearching(false);
                  }
                }}
              />
              </label>
            )}
          </div>
        )}

        {run && !paused && !run.error && (
          <div style={{ marginTop: 18 }}>
            <span className="t-sub tnum">
              <span className="hi">{t.cdProgress(count(doneN), count(run.order.length))}</span>
              {minLeft !== null && ` · ${t.minsLeft(String(minLeft))}`}
            </span>
            <div className="pgbar" role="progressbar" aria-label={t.cdTitle} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.floor(pct)} style={{ "--p": `${pct.toFixed(1)}%`, marginTop: 10 } as React.CSSProperties} />
          </div>
        )}
        {paused && (
          <div style={{ marginTop: 18 }}>
            <Message error sub={t.scratched}>{t.cantReadTrack(String(paused.track))}</Message>
          </div>
        )}
        {run?.error && (
          <div style={{ marginTop: 18 }}>
            <Message error>{run.error}</Message>
          </div>
        )}

        <div className="row2">
          {running ? (
            <Button className="w1" disabled={run.canceling} onClick={cancel}>
              {run.canceling ? t.cancelingSync : t.abort}
            </Button>
          ) : paused ? (
            <>
              <Button kind="primary" className="w1" onClick={() => void ripLoop([paused.track, ...paused.rest.filter((n) => n !== paused.track)], release, false, run!.tries)}>{t.readAgain}</Button>
              <Button kind="text" onClick={() => {
                const rest = paused.rest.filter((n) => n !== paused.track);
                if (rest.length > 0) void ripLoop(rest, release, false, run!.tries);
                else setRun((r) => (r ? { ...r, paused: null } : r));
              }}>{t.skipTrack}</Button>
            </>
          ) : (
            !allDone && todo.length > 0 && <Button kind="primary" className="w1" icon="input" disabled={!props.hasLibrary} onClick={() => void ripLoop(todo, release, false)}>{t.importStart}</Button>
          )}
          {sw}
        </div>
      </div>
      {cddbOpen && (
        <Dialog
          title={t.cdCddbTitle}
          width={560}
          busy={cddbSaving}
          onClose={() => setCddbOpen(false)}
          foot={
            <>
              <Button kind="text" onClick={() => void api.openDoc("cddb")}>{t.cdCddbGuide}</Button>
              <div className="h8">
                <Button large className="w1" disabled={cddbSaving} onClick={() => setCddbOpen(false)}>{t.cancel}</Button>
                <Button kind="primary" large className="w1" disabled={cddbSaving} onClick={() => void saveCddb()}>{t.save}</Button>
              </div>
            </>
          }
        >
          <div className="v16" style={{ gap: 12 }}>
            <span className="t-sub">{t.cdCddbNote}</span>
            <div className="v16" style={{ gap: 6 }}>
              <span className="t-sub">{t.cdCddbUrl}</span>
              <Field
                width="w3"
                autoFocus
                value={cddbDraft}
                label={t.cdCddbUrl}
                placeholder={t.off}
                error={!!cddbErr}
                onEnter={() => void saveCddb()}
                onChange={(v) => {
                  setCddbDraft(v);
                  setCddbErr(null);
                }}
              />
            </div>
            {cddbErr && <Message error>{cddbErr}</Message>}
          </div>
        </Dialog>
      )}
    </>,
    <>
      <section className="tc" aria-label={t.songsTable}>
        {disc.tracks.map((x) => {
          const n = x.number;
          const s = stateOf(n);
          const on = picked.has(n);
          const cur = run?.current === n;
          return (
            <div key={n} className={cur || s === "error" ? "tr on" : s === "waiting" && running ? "tr wait" : !on ? "tr wait" : "tr"}>
              <span className="n tnum">{n}</span>
              <span className="ellipsis" title={titleOf(n)}>{titleOf(n)}</span>
              <span className="s">
                {cur ? (
                  <span className="hi">
                    <span className="tnum">{Math.floor((run?.ratio ?? 0) * 100)}</span> %
                    <span className="pgbar" style={{ "--p": `${((run?.ratio ?? 0) * 100).toFixed(1)}%` } as React.CSSProperties} />
                  </span>
                ) : s === "error" ? (
                  <span className="warn">{t.readErrorTry(run?.tries[n] ?? 1)}</span>
                ) : !on && s !== "done" ? (
                  t.skipped
                ) : null}
              </span>
              <span className="d tnum">{duration(x.seconds)}</span>
              <span className="ck">
                {s === "done" ? (
                  <Icon name="check" size={18} label={t.done} />
                ) : (
                  !running && !continuous && (
                    <Check
                      checked={on}
                      onChange={(v) =>
                        setPicked((p) => {
                          const next = new Set(p);
                          if (v) next.add(n);
                          else next.delete(n);
                          return next;
                        })
                      }
                    />
                  )
                )}
              </span>
            </div>
          );
        })}
      </section>
      {continuous && todayStrip(running)}
    </>,
  );
}
