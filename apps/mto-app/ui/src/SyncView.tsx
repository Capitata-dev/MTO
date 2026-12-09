// 同期中と同期の結果。アルバムの一覧はそのまま残し、右のパネルだけを進み具合に切り替える。
import { useEffect, useRef, useState, type HTMLAttributes } from "react";
import type { DeviceView, Outcome, SyncAlbumRow } from "./api";
import { DeviceHead } from "./DevicePanel";
import { bytesText, count, when } from "./format";
import { Button, Icon, StateIcon } from "./ui";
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
  return !!o && !s.error && !o.cancelled && !o.disconnected && o.failed.length === 0;
}

/** 同期完了のカード。右上の × で閉じる。 */
export function DoneCard({ sync, device, onClose }: { sync: SyncState; device: DeviceView; onClose: () => void }) {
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
    </div>
  );
}

export function SyncPanel({ sync, device, covers, onCancel, onClose, onResume, onDecline }: { sync: SyncState; device: DeviceView; covers: Record<string, string | null>; onCancel: () => void; onClose: () => void; onResume: () => void; onDecline: () => void }) {
  const ended = !!sync.outcome || !!sync.error;
  return (
    <div className="dv">
      <DeviceHead device={device} state={ended ? undefined : t.syncingNow} disabled onEdit={() => {}} />
      {ended ? <Result sync={sync} device={device} onClose={onClose} onResume={onResume} onDecline={onDecline} /> : <Progress sync={sync} covers={covers} onCancel={onCancel} />}
    </div>
  );
}

function Progress({ sync, covers, onCancel }: { sync: SyncState; covers: Record<string, string | null>; onCancel: () => void }) {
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

function Result({ sync, device, onClose, onResume, onDecline }: { sync: SyncState; device: DeviceView; onClose: () => void; onResume: () => void; onDecline: () => void }) {
  const o = sync.outcome;
  const failed = o?.failed.length ?? 0;
  const sent = (sync.carriedOk ?? 0) + (o ? o.copied + o.adopted : 0);
  const done = sync.okCount;
  const close = <Button kind="text" onClick={onClose}>{t.close}</Button>;
  // 切断のあとつなぎ直したら、数秒数えてから自動で続きを始める。
  const reconnected = !!o?.disconnected && device.connected;
  const left = useCountdown(reconnected, onResume);
  const transferred = sync.totalTracks > 0 && (
    <div className="res-num">
      <span className="n-hero l">{count(done)}</span>
      <span className="t-body dim tnum">{t.ofTransferred(count(sync.totalTracks))}</span>
    </div>
  );
  const remaining = count(Math.max(0, sync.totalTracks - done));

  // 途中で同期できなくなった：理由を1行と、転送済みの数。続きから同期できるようにする。
  if (sync.error) {
    return (
      <>
        <div className="res-mid">
          <div className="c-state">
            <Icon name="error" size={48} className="err" />
            <h3 className="t-title">{t.syncFailed}</h3>
            <span className="t-sub" style={{ marginTop: -8 }} title={sync.error}>{errorReason(sync.error)}</span>
          </div>
          {transferred}
        </div>
        {sync.totalTracks > 0 && <span className="t-sub" style={{ textAlign: "center" }}>{t.remainingNext(remaining)}</span>}
        <div className="c-acts">
          {device.connected && <Button kind="primary" large onClick={onResume}>{t.resumeSync}</Button>}
          {close}
        </div>
      </>
    );
  }

  if (reconnected) {
    return (
      <>
        <div className="res-mid">
          <div className="c-state">
            <Icon name="usb" size={48} />
            <h3 className="t-title">{t.reconnected}</h3>
          </div>
          {transferred}
        </div>
        <span className="t-sub tnum" style={{ textAlign: "center" }} aria-live="polite">{t.resumeIn(String(Math.max(0, left)))}</span>
        <div className="c-acts">
          <Button kind="primary" large onClick={onResume}>{t.resumeNow}</Button>
          <Button kind="text" onClick={onDecline}>{t.dontResume}</Button>
        </div>
      </>
    );
  }

  // 接続が切れた・中止した：転送済みの数を大きく出し、続きから同期できるようにする。
  if (o?.disconnected || o?.cancelled) {
    const cut = o.disconnected;
    return (
      <>
        <div className="res-mid">
          <div className="c-state">
            <Icon name={cut ? "usb_off" : "stop_circle"} size={48} className={cut ? "err" : undefined} />
            <h3 className="t-title">{cut ? t.syncDisconnected : t.syncCanceled}</h3>
          </div>
          {transferred}
        </div>
        <span className="t-sub" style={{ textAlign: "center" }}>
          {cut ? t.reconnectSub : t.remainingNext(remaining)}
        </span>
        <div className="c-acts">
          {cut ? (
            <Button kind="primary" large disabled>{t.waitingDevice}</Button>
          ) : (
            <Button kind="primary" large onClick={onResume}>{t.resumeSync}</Button>
          )}
          {close}
        </div>
      </>
    );
  }

  if (failed > 0) {
    return (
      <>
        <div className="res-mid">
          <div className="c-state">
            <Icon name="error" size={48} className="err" />
            <h3 className="t-title">{t.couldntSend(failed)}</h3>
            <span className="t-sub" style={{ marginTop: -8 }}>{t.othersSent(sent)}</span>
          </div>
        </div>
        <ul className="fail">
          {o!.failed.slice(0, 5).map((f, i) => (
            <li key={i} title={f.detail}>
              <span className="t-body ellipsis">{f.album ? `${f.album} · ${f.title}` : f.title}</span>
              <span className="t-sub">{f.reason === "encode" ? t.reasonEncode : f.reason === "read" ? t.reasonRead : f.detail}</span>
            </li>
          ))}
        </ul>
        <div className="c-acts">
          <Button kind="primary" large onClick={onResume}>{t.retry(count(failed))}</Button>
          {close}
        </div>
      </>
    );
  }

  return (
    <>
      <div className="res-mid">
        <div className="c-state">
          <StateIcon state="done" size={48} />
          <h3 className="t-title">{t.syncComplete}</h3>
          {sync.endedAt && <span className="t-sub" style={{ marginTop: -8 }}>{when(sync.endedAt)}</span>}
        </div>
        <div className="res-num">
          <span className="n-hero l">{count(sent)}</span>
          <span className="t-body dim">{t.songsAdded}</span>
        </div>
      </div>
      <div className="kv tnum">
        <span>{t.converted}</span>
        <span>{t.songsN(count(o?.encoded ?? 0))}</span>
        {device.info && (
          <>
            <span>{t.freeShort}</span>
            <span>{bytesText(o?.free_bytes ?? device.info.free_bytes)}</span>
          </>
        )}
      </div>
      <div className="c-acts">
        <Button kind="primary" large onClick={onClose}>{t.close}</Button>
      </div>
    </>
  );
}
