// 同期中と同期の結果。アルバムの一覧はそのまま残し、右のパネルだけを進み具合に切り替える。
import { useEffect, useRef } from "react";
import type { DeviceView, Outcome, SyncAlbumRow } from "./api";
import { DeviceHead } from "./DevicePanel";
import { bytesParts, bytesText, count, when } from "./format";
import { Button, Icon, Message, StateIcon } from "./ui";
import { t } from "./text";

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
 * バーを毎フレーム、なめらかに動かす。実際の進みより少し（約 2 秒分）遅れて付いていき、
 * 動く速さはゆっくりとしか変えない。知らせが曲の切れ目で途切れても、止まったり跳ねたりしない。
 * 数値ではなくバーの見た目のためのもので、正確な割合とは少しずれてよい。
 */
function useSmoothBar(ratio: number) {
  const bar = useRef<HTMLDivElement>(null);
  const latest = useRef(ratio);
  latest.current = ratio;
  useEffect(() => {
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const LAG_MS = 2000; // 実際の進みから、この時間分ほど遅れて付いていく
    const EASE_MS = 1500; // 速さを変えるときの、なじませる時間
    let shown = latest.current;
    let speed = 0; // 割合 / ミリ秒
    let prev = performance.now();
    let raf = 0;
    const frame = (now: number) => {
      const dt = Math.min(now - prev, 100);
      prev = now;
      const actual = latest.current;
      if (reduce) {
        shown = Math.max(shown, actual);
      } else {
        const want = Math.max(0, actual - shown) / LAG_MS;
        speed += (want - speed) * (1 - Math.exp(-dt / EASE_MS));
        shown = Math.min(actual, shown + speed * dt);
      }
      if (bar.current) bar.current.style.width = `${(Math.min(shown, 1) * 100).toFixed(3)}%`;
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, []);
  return bar;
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
}

export function SyncPanel({ sync, device, onCancel, onClose, onResume }: { sync: SyncState; device: DeviceView; onCancel: () => void; onClose: () => void; onResume: () => void }) {
  const ended = !!sync.outcome || !!sync.error;
  return (
    <aside className="panel" aria-label={sync.deviceName}>
      <DeviceHead device={device} disabled onEdit={() => {}} />
      {ended ? <Result sync={sync} device={device} onClose={onClose} onResume={onResume} /> : <Progress sync={sync} onCancel={onCancel} />}
    </aside>
  );
}

function Progress({ sync, onCancel }: { sync: SyncState; onCancel: () => void }) {
  const pct = syncPct(sync);
  const bar = useSmoothBar(syncRatio(sync));
  const albumTitle = sync.albums.find((a) => a.key === sync.currentAlbum)?.title;
  const [doneN, doneU] = bytesParts(syncBytes(sync));
  return (
    <>
      <div className="v16" style={{ gap: 10 }}>
        <span>
          <span className="n-hero">{pct}</span>
          <span className="t-sub"> %</span>
        </span>
        <div className="c-prog" role="progressbar" aria-label={t.regionProgress} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
          <div className="mto-holo" ref={bar} style={{ width: 0 }} />
        </div>
      </div>

      {sync.currentTitle && (
        <div className="v16" style={{ gap: 6, paddingTop: 8 }}>
          <span className="h8" style={{ justifyContent: "space-between" }}>
            <span className="t-sub">{t.nowSending}</span>
            {sync.encoding && <span className="t-sub">{t.toFormat(sync.encoding)}</span>}
          </span>
          <span className="t-body ellipsis">{sync.currentTitle}{albumTitle ? ` · ${albumTitle}` : ""}</span>
        </div>
      )}

      <div className="kv tnum" style={{ paddingTop: 8 }}>
        <span>{t.songsSent}</span>
        <span>{count(sync.finished)} / {count(sync.totalTracks)}</span>
        <span>{t.dataSent}</span>
        <span>{doneN} {doneU} / {bytesText(sync.totalBytes)}</span>
      </div>

      <div className="c-acts">
        <Button large icon="stop" onClick={onCancel}>{t.cancelSync}</Button>
      </div>
      <span className="t-sub mute" style={{ textAlign: "center" }}>{t.cancelSyncSub}</span>
    </>
  );
}

function Result({ sync, device, onClose, onResume }: { sync: SyncState; device: DeviceView; onClose: () => void; onResume: () => void }) {
  const o = sync.outcome;
  const failed = o?.failed.length ?? 0;
  const sent = o ? o.copied + o.adopted : 0;
  const done = sync.okCount;
  const close = <Button kind="text" onClick={onClose}>{t.close}</Button>;

  if (sync.error) {
    return (
      <>
        <div className="res-mid">
          <Message error>{sync.error}</Message>
        </div>
        <div className="c-acts">
          <Button kind="primary" large onClick={onClose}>{t.close}</Button>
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
          <div className="res-num">
            <span className="n-hero l">{count(done)}</span>
            <span className="t-body dim tnum">{t.ofTransferred(count(sync.totalTracks))}</span>
          </div>
        </div>
        <span className="t-sub" style={{ textAlign: "center" }}>
          {cut ? t.reconnectSub : t.remainingNext(count(Math.max(0, sync.totalTracks - done)))}
        </span>
        <div className="c-acts">
          {cut && !device.connected ? (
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
