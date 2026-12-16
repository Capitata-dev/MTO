// 同期中と同期の結果。アルバムの一覧はそのまま残し、右のパネルだけを進み具合に切り替える。
import { useEffect, useRef, useState, type HTMLAttributes } from "react";
import type { DeviceView, Outcome, PlaylistSummary, SyncAlbumRow, SyncEvent, SyncWait } from "./api";
import { DeviceHead } from "./DevicePanel";
import { bytesText, count } from "./format";
import { Button, Icon, StateIcon, type IconName } from "./ui";
import { t } from "./text";
import { reducedMotion } from "./prefs";
import { useMarquee, useRollIn } from "./motion";

/** 送り終えた量。送っている曲の、書き進めた分も含める。 */
export function syncBytes(s: SyncState): number {
  return s.bytesDone + Math.min(s.curBytes, s.pendingBytes ?? 0);
}

/** 進んだ割合（0〜1）。量で数える。量が分からなければ曲数で数える。 */
function syncRatio(s: SyncState): number {
  if (s.totalBytes > 0) return Math.min(1, syncBytes(s) / s.totalBytes);
  return s.totalTracks ? s.finished / s.totalTracks : 0;
}

/**
 * バーを毎フレーム少しずつ動かす。知らせは曲の切れ目などで途切れるので、
 * 最近の進む速さから少し先を見込み、そこへ寄せていく。戻ることはしない。
 * 長さを変えるのではなく、枠の中で横に滑らせて描く。1 px に満たない動きも途切れずに見える。
 * 数値ではなくバーの見た目のためのもので、正確な割合とは少しずれてよい。
 */
function useSmoothBar(ratio: number) {
  const bar = useRef<HTMLDivElement>(null);
  const latest = useRef(ratio);
  latest.current = ratio;
  useEffect(() => {
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let shown = latest.current;
    let known = latest.current;
    let knownAt = performance.now();
    let rate = 0; // 割合 / ミリ秒
    let prev = knownAt;
    let raf = 0;
    const frame = (now: number) => {
      const actual = latest.current;
      if (actual !== known) {
        const dt = now - knownAt;
        if (dt > 0 && actual > known) {
          const r = (actual - known) / dt;
          rate = rate ? rate * 0.7 + r * 0.3 : r;
        }
        known = actual;
        knownAt = now;
      }
      if (reduce) {
        shown = Math.max(shown, actual);
      } else {
        // 知らせが途切れても 1.5 秒までは同じ速さで進むとみなす。
        const target = Math.min(1, actual + rate * Math.min(now - knownAt, 1500));
        const k = 1 - Math.exp(-(now - prev) / 250);
        shown = Math.max(shown, shown + (target - shown) * k);
      }
      prev = now;
      if (bar.current) bar.current.style.transform = `translateX(${((Math.min(shown, 1) - 1) * 100).toFixed(4)}%)`;
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, []);
  return bar;
}

/** なめらかに伸びるバー。`ratio` は 0〜1。 */
export function GlideBar({ ratio, className, ...rest }: { ratio: number } & HTMLAttributes<HTMLDivElement>) {
  const bar = useSmoothBar(ratio);
  return (
    <div {...rest} className={className ? `c-prog ${className}` : "c-prog"}>
      <div className="mto-holo c-prog-fill" ref={bar} />
    </div>
  );
}

/**
 * アルバムの進み具合（0〜1）。前から入っている曲と、送っている曲の書き進めた分も含める。
 * `albumTracks` はライブラリでのそのアルバムの曲数。
 */
export function albumRatio(s: SyncState, key: string, albumTracks: number): number {
  if (albumTracks <= 0) return 0;
  const row = s.albums.find((r) => r.key === key);
  const before = albumTracks - (row?.tracks ?? albumTracks);
  const done = s.doneByAlbum[key] ?? 0;
  const part = s.currentAlbum === key && s.pendingBytes ? Math.min(1, s.curBytes / s.pendingBytes) : 0;
  return Math.min(1, (before + done + part) / albumTracks);
}

export function syncPct(s: SyncState): number {
  return Math.floor(syncRatio(s) * 100);
}

export interface SyncState {
  deviceKey: string;
  deviceName: string;
  albums: SyncAlbumRow[];
  totalTracks: number;
  totalBytes: number;
  index: number;
  finished: number;
  bytesDone: number;
  pendingBytes?: number;
  /** 送っている曲の、書き進めた量。 */
  curBytes: number;
  doneByAlbum: Record<string, number>;
  currentAlbum: string | null;
  currentTitle: string | null;
  encoding: string | null;
  outcome: Outcome | null;
  error: string | null;
  endedAt: number | null;
  /** 転送できた曲の数（失敗を除く）。 */
  okCount: number;
  /** 中止を押した（転送中の曲を書き終えるまで待っている）。 */
  canceling?: boolean;
  /** 再開したとき、前の同期から引き継いだ曲数と量。 */
  carriedOk?: number;
  carriedBytes?: number;
  /** 今回の同期で転送を始めた時刻（ミリ秒）と、そのときの転送済みの量。残り時間の見積もりに使う。 */
  startedAt?: number;
  startedBytes?: number;
  /** MTO Link：同期の前にスマホで待っている（まだ始めていない）。 */
  wait?: SyncWait;
}

/** 同期の知らせを数える。裏側（background.rs の apply）と同じ数え方。 */
export function reduceSync(s: SyncState, e: SyncEvent): SyncState {
  switch (e.kind) {
    case "waiting":
      return { ...s, wait: e.wait };
    case "started":
      return { ...s, wait: undefined, albums: e.albums, totalTracks: e.total_tracks + (s.carriedOk ?? 0), totalBytes: e.total_bytes + (s.carriedBytes ?? 0), startedAt: Date.now(), startedBytes: s.bytesDone };
    case "track":
      return { ...s, index: e.index, currentAlbum: e.album, currentTitle: e.title, encoding: null, pendingBytes: e.bytes, curBytes: 0 };
    case "bytes":
      return { ...s, curBytes: e.done };
    case "encoding":
      return { ...s, encoding: e.tag };
    case "finished":
      return {
        ...s,
        finished: s.finished + 1,
        curBytes: 0,
        okCount: s.okCount + (e.ok ? 1 : 0),
        bytesDone: s.bytesDone + (e.ok ? (s.pendingBytes ?? 0) : 0),
        doneByAlbum: { ...s.doneByAlbum, [e.album]: (s.doneByAlbum[e.album] ?? 0) + 1 },
      };
  }
}

/** MTO Link のスマホが同期の前に待っているところ（送り始める前）。 */
export function syncWaiting(s: SyncState): boolean {
  return !!s.wait && !s.outcome && !s.error && !s.startedAt;
}

/**
 * MTO Link：同期の前の待ち（スマホと同じ秒数）と、「今回は同期しない」のカード（LinkPc の板）。
 * スマホで押しても PC で押しても同じ。
 */
export function WaitCard({ wait, onGo, onSkip }: { wait: SyncWait | "skipped"; onGo: () => void; onSkip?: () => void }) {
  if (wait === "skipped" || wait.state === "skipped") {
    return (
      <div className="ebox" role="status">
        <span className="hd"><Icon name="pause" className="dim3" />{t.linkSkip}</span>
        <div className="bt">
          <Button kind="primary" large onClick={onGo}>{t.linkSyncNow}</Button>
        </div>
      </div>
    );
  }
  return (
    <div className="ebox" role="status">
      <span className="hd"><Icon name="usb" className="hi" />{t.linkJoined}</span>
      <span className="t-sub tnum" aria-live="polite">{t.linkSyncIn(String(Math.ceil(wait.left_ms / 1000)))}</span>
      <div className="bt">
        <Button kind="primary" large onClick={onGo}>{t.linkSyncNow}</Button>
        {onSkip && <Button kind="text" onClick={onSkip}>{t.linkSkip}</Button>}
      </div>
    </div>
  );
}

/** 同期待ちのカード（「同期待ち」は機器の名前の段に出る）。ほかの機器の同期が終わったら始める。取り消せる。 */
export function QueuedCard({ after, onCancel }: { after: string; onCancel: () => void }) {
  return (
    <div className="ebox" role="status">
      <span className="hd"><Icon name="schedule" className="dim3" />{t.queuedAfter(after)}</span>
      <div className="bt">
        <Button kind="text" onClick={onCancel}>{t.cancel}</Button>
      </div>
    </div>
  );
}

/** 残り時間（分）。始めて 10 秒たつまでは、速さが落ち着かないので出さない。 */
function minutesLeft(sync: SyncState): number | null {
  if (!sync.startedAt) return null;
  const secs = (Date.now() - sync.startedAt) / 1000;
  const sent = syncBytes(sync) - (sync.startedBytes ?? 0);
  if (secs < 10 || sent <= 0) return null;
  const rest = Math.max(0, sync.totalBytes - syncBytes(sync));
  return Math.max(1, Math.ceil(rest / (sent / secs) / 60));
}

/** 何事もなく終わった同期。結果はいつもの機器の欄の上にカードで出す（NewSyncDone の板）。 */
export function syncCleanDone(s: SyncState): boolean {
  const o = s.outcome;
  return !!o && !s.error && !o.cancelled && !o.skipped && !o.disconnected && o.failed.length === 0;
}

/** 同期完了のカード。右上の × で閉じる。 */
export function DoneCard({ sync, device, onClose, onEject }: { sync: SyncState; device: DeviceView; onClose: () => void; onEject?: () => void }) {
  const o = sync.outcome!;
  const sent = (sync.carriedOk ?? 0) + o.copied + o.adopted;
  return (
    <div className="rs" role="status">
      <button type="button" className="c-btn icon dim2 x" aria-label={t.close} title={t.close} onClick={onClose}>
        <Icon name="close" />
      </button>
      <span className="h8">
        <StateIcon state="done" size={24} />
        <span className="t-head">{t.syncDone}</span>
      </span>
      <span>
        <span className="n-hero">{count(sent)}</span>
        <span className="t-sub">{t.songsAdded}</span>
      </span>
      <div className="kv2 tnum">
        {o.encoded > 0 && (
          <>
            <span>{t.convertedL}</span>
            <span>{t.songsN(count(o.encoded))}</span>
          </>
        )}
        {(o.free_bytes ?? device.info?.free_bytes) != null && (
          <>
            <span>{t.freeShort}</span>
            <span>{bytesText(o.free_bytes ?? device.info!.free_bytes)}</span>
          </>
        )}
      </div>
      {onEject && device.info?.transport === "drive" && (
        <span>
          <button type="button" className="c-btn" onClick={onEject}>
            <Icon name="eject" />
            {t.eject}
          </button>
        </span>
      )}
    </div>
  );
}

/** 同期で機器に入れるプレイリストの行（接続時の確認と同期中）。ジャケットは中の曲のアルバム 4 枚。 */
export function PlaylistRows({ lists, covers, done }: { lists: PlaylistSummary[]; covers: Record<string, string | null>; done?: boolean }) {
  return (
    <div className="syl">
      {lists.map((p) => (
        <div key={p.id}>
          <span className="mx4" aria-hidden="true">
            {[0, 1, 2, 3].map((i) => {
              const c = covers[p.album_keys[i] ?? ""];
              return <i key={i} style={c ? { backgroundImage: `url(${c})` } : undefined} />;
            })}
          </span>
          <span style={{ minWidth: 0 }}>
            <span className="t">{p.name}</span>
            <span className="a tnum">{[t.songsN(count(p.tracks)), p.refresh && t.refreshShort[p.refresh]].filter(Boolean).join(" · ")}</span>
          </span>
          <span className="s">{done && <StateIcon state="done" size={16} />}</span>
        </div>
      ))}
    </div>
  );
}

/** 同期中の機器の欄。終わったら（うまくいってもいかなくても）いつもの機器の欄にカードを重ねて出す。 */
export function SyncPanel({ sync, device, covers, lists, onCancel }: { sync: SyncState; device: DeviceView; covers: Record<string, string | null>; lists: PlaylistSummary[]; onCancel: () => void }) {
  return (
    <div className="dv">
      <DeviceHead device={device} state={t.syncingNow} disabled onEdit={() => {}} />
      <Progress sync={sync} covers={covers} lists={lists} onCancel={onCancel} />
    </div>
  );
}

function Progress({ sync, covers, lists, onCancel }: { sync: SyncState; covers: Record<string, string | null>; lists: PlaylistSummary[]; onCancel: () => void }) {
  const pct = syncPct(sync);
  const left = minutesLeft(sync);
  const pctRef = useRef<HTMLSpanElement>(null);
  useRollIn(pctRef, pct);
  const titleRef = useRef<HTMLSpanElement>(null);
  useMarquee(titleRef, sync.currentTitle ?? "");
  const cur = sync.currentAlbum ? covers[sync.currentAlbum] : null;
  return (
    <>
      <div className="v16" style={{ gap: 12 }}>
        <span>
          <span ref={pctRef} className="n-hero">{pct}</span>
          <span className="t-sub"> %</span>
        </span>
        <GlideBar ratio={syncRatio(sync)} role="progressbar" aria-label={t.regionProgress} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} />
        <span className="t-sub tnum">
          {t.syncLine(count(sync.finished), count(sync.totalTracks))}
          {left !== null && ` · ${t.minsLeft(String(left))}`}
        </span>
      </div>

      {sync.currentTitle && (
        <div className="sy-now">
          <i style={cur ? { backgroundImage: `url(${cur})` } : undefined} />
          <span style={{ minWidth: 0 }}>
            <span ref={titleRef} className={reducedMotion() ? "t ellipsis" : "t marquee"}>
              <span>{sync.currentTitle}</span>
            </span>
            {sync.encoding && <span className="t-sub tnum">{t.toFormat(sync.encoding)}</span>}
          </span>
        </div>
      )}

      <div className="dvb">
        <div className="syl">
          {sync.albums.map((a) => {
            const done = (sync.doneByAlbum[a.key] ?? 0) >= a.tracks;
            const now = sync.currentAlbum === a.key && !done;
            const c = covers[a.key];
            return (
              <div key={a.key}>
                <i style={c ? { backgroundImage: `url(${c})` } : undefined} />
                <span style={{ minWidth: 0 }}>
                  <span className="t">{a.title}</span>
                  <span className="a">{t.albumLine(a.artist, count(a.tracks))}</span>
                </span>
                <span className="s">{done ? <StateIcon state="done" size={16} /> : now && a.convert ? <span className="hi">{t.toFormat(a.convert)}</span> : null}</span>
              </div>
            );
          })}
        </div>
        {lists.length > 0 && (
          <>
            <p className="stl tnum">{t.syncPlaylists(count(lists.length))}</p>
            {/* プレイリストのファイルは曲を送り終えてから書くので、曲がすべて済んだら済みにする。 */}
            <PlaylistRows lists={lists} covers={covers} done={syncPct(sync) >= 100} />
          </>
        )}
      </div>

      <div className="dfoot">
        <span />
        <Button className="w1" disabled={sync.canceling} onClick={onCancel}>{sync.canceling ? t.cancelingSync : t.abortSync}</Button>
      </div>
    </>
  );
}

/** つなぎ直してから自動で続きを始めるまでの秒数。 */
const RESUME_SECONDS = 5;

/** 同期のエラーを、画面に出す理由の1行にする。OS のエラーは機器への書き込みの失敗として出す。 */
function errorReason(e: string): string {
  if (/os error (112|39)\b/.test(e)) return t.deviceFull;
  if (/os error \d+/.test(e)) return t.cantWriteDevice;
  return e;
}

/** active の間、1秒ずつ数え、0 になったら done を呼ぶ。残りの秒数を返す。 */
function useCountdown(active: boolean, done: () => void): number {
  const [left, setLeft] = useState(RESUME_SECONDS);
  const fire = useRef(done);
  fire.current = done;
  useEffect(() => {
    if (!active) {
      setLeft(RESUME_SECONDS);
      return;
    }
    let n = RESUME_SECONDS;
    setLeft(n);
    const h = window.setInterval(() => {
      n -= 1;
      setLeft(n);
      if (n <= 0) {
        window.clearInterval(h);
        fire.current();
      }
    }, 1000);
    return () => window.clearInterval(h);
  }, [active]);
  return left;
}

/** うまくいかなかった同期の、機器名の下の1行。 */
export function resultState(sync: SyncState, device: DeviceView): string | undefined {
  const o = sync.outcome;
  if (sync.error) return t.syncStopped;
  if (o?.disconnected) return device.connected ? t.connectedState : t.notConnected;
  return undefined;
}

/**
 * うまくいかなかった同期のカード（NewSyncErrors の板）。機器の欄の上に出す。
 * 一部の曲を転送できなかった / 途中で抜いた / つなぎ直した / 書き込めなくなった / 中止した。
 */
export function ResultCard({ sync, device, onClose, onResume, onDecline, onChangeItems }: { sync: SyncState; device: DeviceView; onClose: () => void; onResume: () => void; onDecline: () => void; onChangeItems: () => void }) {
  const o = sync.outcome;
  const failed = o?.failed.length ?? 0;
  const reconnected = !!o?.disconnected && device.connected;
  const left = useCountdown(reconnected, onResume);
  const sent = sync.totalTracks > 0 && <span className="t-sub tnum">{t.sentOfN(count(sync.okCount), count(sync.totalTracks))}</span>;
  const head = (icon: IconName, cls: string | undefined, text: string, title?: string) => (
    <span className="hd" title={title}>
      <Icon name={icon} className={cls} />
      {text}
    </span>
  );

  if (sync.error) {
    const reason = errorReason(sync.error);
    return (
      <div className="ebox" role="alert">
        {head("error", "err", reason === sync.error ? t.cantWriteDevice : reason, sync.error)}
        {sent}
        <div className="bt">
          <Button kind="primary" large onClick={onChangeItems}>{t.changeSyncItems}</Button>
          {device.connected && <Button kind="text" onClick={onResume}>{t.resumeSync}</Button>}
        </div>
      </div>
    );
  }
  if (reconnected) {
    return (
      <div className="ebox" role="status">
        {head("usb", "hi", t.reconnected)}
        <span className="t-sub tnum" aria-live="polite">{t.resumeIn(String(Math.max(0, left)))}</span>
        <div className="bt">
          <Button kind="primary" large onClick={onResume}>{t.resumeNow}</Button>
          <Button kind="text" onClick={onDecline}>{t.dontResume}</Button>
        </div>
      </div>
    );
  }
  if (o?.disconnected) {
    return (
      <div className="ebox" role="status">
        {head("usb_off", "dim3", t.syncDisconnected)}
        {sent}
        <span className="t-sub">{t.reconnectSub}</span>
      </div>
    );
  }
  if (o?.cancelled) {
    return (
      <div className="ebox" role="status">
        <button type="button" className="c-btn icon dim2 x" aria-label={t.close} title={t.close} onClick={onClose}><Icon name="close" /></button>
        {head("stop_circle", "dim3", t.syncCanceled)}
        {o.cancelled_on_phone && sync.totalTracks > 0 ? <span className="t-sub tnum">{t.linkCanceledOnPhone(count(sync.okCount), count(sync.totalTracks))}</span> : sent}
        <div className="bt">
          <Button kind="primary" large onClick={onResume}>{t.resumeSync}</Button>
        </div>
      </div>
    );
  }
  return (
    <div className="ebox" role="alert">
      {head("error", "err", t.couldntSend(failed))}
      {sent}
      <div className="fl">
        {o!.failed.slice(0, 5).map((f, i) => (
          <div key={i} title={f.detail}>
            <span className="ellipsis">{f.album ? `${f.title} · ${f.album}` : f.title}</span>
            <span className="r">{f.reason === "encode" ? t.reasonEncode : f.reason === "read" ? t.reasonRead : f.detail}</span>
          </div>
        ))}
      </div>
      <div className="bt">
        <Button kind="primary" large onClick={onResume}>{t.retry(count(failed))}</Button>
        <Button kind="text" onClick={onClose}>{t.close}</Button>
      </div>
    </div>
  );
}
