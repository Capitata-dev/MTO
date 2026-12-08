// CD の取り込み。盤の様子を数秒ごとに見に行き、入れ替えに気づく。
// 上に盤の情報と MusicBrainz の候補、真ん中に進み具合、下に曲の表。
// 読めない所があれば無音で埋めずにその曲で止め、その曲だけ再試行できる。
import { useEffect, useRef, useState } from "react";
import { api, type CdReleaseView, type DiscView, type RipEvent, type RipOutcome } from "./api";
import { count, duration } from "./format";
import { Button, Check, Icon, IconButton, Select, StateIcon } from "./ui";
import { t } from "./text";

type RowState = "done" | "reading" | "waiting" | "error";

interface Run {
  /** 今回取り込む曲（チェックした曲のうち、まだライブラリにないもの）。 */
  order: number[];
  rows: Record<number, RowState>;
  ratio: number;
  current: number | null;
  /** 読み終えた曲の長さ（秒）。残り時間の見積もりに使う。 */
  doneSecs: number;
  /** 速さを測る目印。読み始めは回転が上がるまで遅いので、始めからの平均ではなく直近の速さを使う。 */
  marks: Mark[];
  canceling: boolean;
  outcome: RipOutcome | null;
  error: string | null;
}

const POLL_MS = 3000;
/** 速さを測る区間。 */
const MARK_MS = 10_000;

interface Mark {
  t: number;
  done: number;
}

/** 目印を足す。直近の2つだけを残す。 */
function addMark(marks: Mark[], done: number): Mark[] {
  const now = Date.now();
  const last = marks[marks.length - 1];
  if (last && now - last.t < MARK_MS) return marks;
  return [...marks, { t: now, done }].slice(-2);
}

export function CdImport(props: { drive: string; product: string; hasLibrary: boolean; lookup: boolean; onImported: () => void }) {
  const [disc, setDisc] = useState<DiscView | null>(null);
  const [release, setRelease] = useState<string | null>(null);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [covers, setCovers] = useState<Record<string, string | null>>({});
  const [run, setRun] = useState<Run | null>(null);
  /** トレーが開いているか（分からなければ null）。 */
  const [trayOpen, setTrayOpen] = useState<boolean | null>(null);
  const [trayBusy, setTrayBusy] = useState(false);
  const discId = disc?.state === "ready" ? disc.disc_id : null;
  const running = !!run && !run.outcome && !run.error;
  const runningRef = useRef(false);
  runningRef.current = running;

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

  // 盤が替わったら、候補の先頭（Disc ID が一致したもの）を選び、全曲にチェックを入れる。
  useEffect(() => {
    if (!disc || disc.state !== "ready") {
      setRun(null);
      return;
    }
    setRelease(disc.releases[0]?.release_id ?? null);
    setPicked(new Set(disc.tracks.map((x) => x.number)));
    setRun(null);
  }, [discId]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!release || release in covers) return;
    setCovers((c) => ({ ...c, [release]: null }));
    api.cdCover(release).then((url) => setCovers((c) => ({ ...c, [release]: url })), () => undefined);
  }, [release, covers]);

  const title = <h1 className="t-title">{t.cdTitle}</h1>;
  const toggleTray = async () => {
    setTrayBusy(true);
    try {
      setTrayOpen(await api.cdToggleTray(props.drive));
    } catch (e) {
      console.error(e);
    } finally {
      setTrayBusy(false);
    }
  };
  // トレーの開閉。1つのボタンで開く・閉じるを切り替える。取り込み中は押せない。
  const head = (
    <div style={{ height: 32, display: "flex", alignItems: "center", justifyContent: "space-between", gap: 16 }}>
      <div className="h8" style={{ alignItems: "baseline", gap: 12 }}>
        {title}
        <span className="t-sub" title={props.product}>{props.drive}</span>
      </div>
      <IconButton icon="eject" label={trayOpen ? t.closeTray : t.openTray} disabled={running || trayBusy} onClick={() => void toggleTray()} />
    </div>
  );

  if (!disc)
    return (
      <main className="main" style={{ position: "relative" }}>
        {head}
        <div className="c-state c-center">
          <Icon name="album" size={48} />
          <span className="t-head">{t.readingCd}</span>
        </div>
      </main>
    );
  if (disc.state !== "ready") {
    return (
      <main className="main" style={{ position: "relative" }}>
        {head}
        <div className="c-state c-center">
          <Icon name={disc.state === "no-audio" ? "error" : "album"} size={48} className={disc.state === "no-audio" ? "err" : undefined} />
          <span className="t-head">{disc.state === "no-audio" ? t.noAudio : t.insertCd}</span>
        </div>
      </main>
    );
  }

  const rel = disc.releases.find((r) => r.release_id === release) ?? null;
  const existing = new Set(rel ? rel.existing : disc.unknown_existing);
  const folder = rel ? rel.folder : disc.unknown_folder;
  const albumTitle = rel?.title ?? "Audio CD";
  const exact = disc.releases.some((r) => r.exact);
  const relName = (r: CdReleaseView) => (r.disc_total > 1 ? `${r.title}（${r.disc_number}/${r.disc_total}）` : r.title);
  const year = rel?.date?.slice(0, 4);
  const summary = [year, t.songsN(count(disc.tracks.length)), duration(disc.total_seconds), rel?.country].filter(Boolean).join(" · ");
  const secsOf = (n: number) => disc.tracks.find((x) => x.number === n)?.seconds ?? 0;
  const trackInfo = (n: number) => {
    const tr = rel?.tracks.find((x) => x.number === n);
    return { title: tr?.title ?? `Track ${String(n).padStart(2, "0")}`, artist: tr?.artist ?? "" };
  };

  const start = async (order: number[]) => {
    if (order.length === 0) return;
    const rows: Record<number, RowState> = {};
    for (const n of order) rows[n] = "waiting";
    setRun((prev) => ({
      order,
      rows: { ...(prev?.rows ?? {}), ...rows },
      ratio: 0,
      current: null,
      doneSecs: 0,
      marks: [{ t: Date.now(), done: 0 }],
      canceling: false,
      outcome: null,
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
    try {
      const outcome = await api.cdRip(props.drive, rel?.release_id ?? null, order);
      setRun((r) => {
        if (!r) return r;
        const rows = { ...r.rows };
        for (const n of r.order) if (rows[n] !== "done") rows[n] = "waiting";
        if (outcome.unreadable) rows[outcome.unreadable.track] = "error";
        return { ...r, rows, current: null, outcome };
      });
      if (outcome.done.length > 0) props.onImported();
    } catch (e) {
      setRun((r) => (r ? { ...r, current: null, error: String(e) } : r));
    } finally {
      un();
    }
  };

  // チェックした曲のうち、まだ取り込んでいないもの。
  const todo = disc.tracks.map((x) => x.number).filter((n) => picked.has(n) && !existing.has(n) && run?.rows[n] !== "done");
  const failed = run?.outcome?.unreadable ?? null;

  // 進み具合は曲の長さで数える（読む速さは長さにほぼ比例する）。
  let pct = 0;
  let minLeft: number | null = null;
  if (run) {
    const total = run.order.reduce((a, n) => a + secsOf(n), 0);
    const done = run.doneSecs + (run.current ? secsOf(run.current) * run.ratio : 0);
    pct = total > 0 ? Math.min(100, Math.floor((done / total) * 100)) : 0;
    // 最初の区間（回転が上がるまで）は見積もらない。
    const from = run.marks.length === 2 ? run.marks[0] : null;
    if (running && from && from.done > 0 && done > from.done) {
      const rate = (done - from.done) / ((Date.now() - from.t) / 1000);
      minLeft = Math.max(1, Math.ceil((total - done) / rate / 60));
    }
  }

  const statusOf = (n: number) => {
    if (!picked.has(n)) return <span className="t-sub mute">{t.skipped}</span>;
    const s = run?.rows[n] ?? (existing.has(n) ? "done" : null);
    if (s === "done") return <span role="img" aria-label={t.done} title={t.done}><StateIcon state="done" /></span>;
    if (s === "reading") return <span className="t-sub tnum" style={{ color: "var(--silver-hi)" }}>{t.readingPct(Math.floor((run?.ratio ?? 0) * 100))}</span>;
    if (s === "error") return <span className="t-sub err">{t.readErrors}</span>;
    if (s === "waiting" && running) return <span className="t-sub mute">{t.waiting}</span>;
    return null;
  };

  return (
    <main className="main">
      {head}

      <section aria-label={albumTitle} style={{ display: "grid", gridTemplateColumns: "160px minmax(0, 1fr)", gap: 24, alignItems: "start" }}>
        {release && covers[release] ? (
          <img src={covers[release]!} alt="" width={160} height={160} style={{ objectFit: "cover" }} />
        ) : (
          <div style={{ width: 160, height: 160, background: "var(--f1)", display: "grid", placeItems: "center" }} className="mute">
            <Icon name="album" size={48} />
          </div>
        )}
        <div className="v16" style={{ gap: 4, minWidth: 0 }}>
          <h2 className="t-head">{albumTitle}</h2>
          {rel && <span className="t-body dim">{rel.artist}</span>}
          <span className="t-sub mute tnum">{summary}</span>
          {folder && <span className="t-sub mute" style={{ marginTop: 8, wordBreak: "break-all" }}>{t.savingTo(folder, "FLAC")}</span>}
          {disc.releases.length > 0 ? (
            <>
              {/* 盤の候補はふだん確かめるだけ（ケ）なので、見出しなしのプルダウンにしまう */}
              <div style={{ marginTop: 12 }}>
                <Select<string>
                  width="w2"
                  menuWidth="w3"
                  value={release ?? ""}
                  label={t.whichRelease}
                  title={t.whichRelease}
                  disabled={running}
                  options={disc.releases.map((r) => [r.release_id, relName(r)])}
                  subs={Object.fromEntries(disc.releases.map((r) => [r.release_id, r.exact ? t.exactMatch : t.similarLength]))}
                  onChange={setRelease}
                />
              </div>
              {/* 長さが近い盤しかないときは、間違っているかもしれないので一言だけ上げる */}
              {!exact && <span className="t-sub" style={{ marginTop: 4, color: "var(--silver-hi)" }}>{t.noExactMatch}</span>}
            </>
          ) : (
            // 設定で調べないことにしているときは、見つからないとは言わない。
            props.lookup && !disc.lookup_error && <span className="t-sub" style={{ marginTop: 8 }}>{t.noMatches}</span>
          )}
        </div>
      </section>

      {disc.lookup_error && (
        <div className="h8" style={{ alignItems: "flex-start" }}>
          <Icon name="error" className="err" />
          <span className="t-body" style={{ paddingTop: 0.5 }}>{t.mbOffline}</span>
        </div>
      )}

      {run && (
        <div className="v16" style={{ gap: 10 }}>
          <span className="h8" style={{ alignItems: "baseline", justifyContent: "space-between" }}>
            <span>
              <span className="n-hero">{pct}</span>
              <span className="t-sub"> %</span>
            </span>
            {minLeft !== null && <span className="t-sub tnum">{t.minLeft(String(minLeft))}</span>}
          </span>
          <div className="c-prog" role="progressbar" aria-label={t.cdTitle} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
            <div className="mto-holo" style={{ width: `${pct}%` }} />
          </div>
        </div>
      )}

      <section aria-label={t.songsTable} style={{ minWidth: 0, display: "flex", flexDirection: "column" }}>
        <div className="trow cd hd">
          <span />
          <span className="r">{t.colNo}</span>
          <span>{t.colTitle}</span>
          <span>{t.colArtist}</span>
          <span className="r">{t.colTime}</span>
          <span className="r">{t.colStatus}</span>
        </div>
        {disc.tracks.map((x) => {
          const info = trackInfo(x.number);
          const on = picked.has(x.number);
          return (
            <div key={x.number} className={on ? "trow cd" : "trow cd mute"} style={run?.current === x.number ? { background: "var(--f1)" } : undefined}>
              <Check
                checked={on}
                disabled={running}
                onChange={(v) =>
                  setPicked((p) => {
                    const next = new Set(p);
                    if (v) next.add(x.number);
                    else next.delete(x.number);
                    return next;
                  })
                }
              />
              <span className="tnum r mute">{x.number}</span>
              <span className="ellipsis" title={info.title}>{info.title}</span>
              <span className="ellipsis dim" title={info.artist}>{info.artist}</span>
              <span className="tnum r dim">{duration(x.seconds)}</span>
              <span className="r">{statusOf(x.number)}</span>
            </div>
          );
        })}
      </section>

      {failed && (
        <div className="h8" style={{ alignItems: "flex-start" }}>
          <Icon name="error" className="err" />
          <span className="t-sub tnum" style={{ paddingTop: 0.5 }}>{t.cantReadAt(String(failed.track), duration(failed.seconds))}</span>
        </div>
      )}
      {run?.error && (
        <div className="h8" style={{ alignItems: "flex-start" }}>
          <Icon name="error" className="err" />
          <span className="t-sub" style={{ paddingTop: 0.5 }}>{run.error}</span>
        </div>
      )}

      <div className="h8" style={{ marginTop: "auto", justifyContent: "flex-end" }}>
        {running ? (
          <Button className="w1" disabled={run.canceling} onClick={() => { setRun((r) => (r ? { ...r, canceling: true } : r)); void api.cdCancel(); }}>
            {run.canceling ? t.cancelingSync : t.abort}
          </Button>
        ) : failed ? (
          <>
            <Button className="w1" onClick={() => setRun((r) => (r ? { ...r, outcome: { ...r.outcome!, unreadable: null } } : r))}>{t.abort}</Button>
            <Button kind="primary" className="w1" onClick={() => void start([failed.track, ...todo.filter((n) => n !== failed.track)])}>{t.retryTrack(String(failed.track))}</Button>
          </>
        ) : (
          todo.length > 0 && (
            <Button kind="primary" className="w1" disabled={!props.hasLibrary} onClick={() => void start(todo)}>{t.importStart}</Button>
          )
        )}
      </div>
    </main>
  );
}
