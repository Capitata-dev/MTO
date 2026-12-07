// 同期中と同期の結果。アルバムの一覧はそのまま残し、右のパネルだけを進み具合に切り替える。
import type { DeviceView, Outcome, SyncAlbumRow } from "./api";
import { DeviceHead } from "./DevicePanel";
import { bytesParts, bytesText, count, when } from "./format";
import { Button, Message } from "./ui";
import { t } from "./text";

export function syncPct(s: SyncState): number {
  return s.totalTracks ? Math.floor((s.finished / s.totalTracks) * 100) : 0;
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
  doneByAlbum: Record<string, number>;
  currentAlbum: string | null;
  currentTitle: string | null;
  encoding: string | null;
  outcome: Outcome | null;
  error: string | null;
  endedAt: number | null;
}

export function SyncPanel({ sync, device, onCancel, onClose }: { sync: SyncState; device: DeviceView; onCancel: () => void; onClose: () => void }) {
  const ended = !!sync.outcome || !!sync.error;
  return (
    <aside className="panel" aria-label={sync.deviceName}>
      <DeviceHead device={device} disabled onEdit={() => {}} />
      {ended ? <Result sync={sync} onClose={onClose} /> : <Progress sync={sync} onCancel={onCancel} />}
    </aside>
  );
}

function Progress({ sync, onCancel }: { sync: SyncState; onCancel: () => void }) {
  const pct = syncPct(sync);
  const albumTitle = sync.albums.find((a) => a.key === sync.currentAlbum)?.title;
  const [doneN, doneU] = bytesParts(sync.bytesDone);
  return (
    <>
      <div className="v16" style={{ gap: 10 }}>
        <span>
          <span className="n-hero">{pct}</span>
          <span className="t-sub"> %</span>
        </span>
        <div className="c-prog" role="progressbar" aria-label={t.regionProgress} aria-valuemin={0} aria-valuemax={sync.totalTracks} aria-valuenow={sync.finished}>
          <div className="mto-holo" style={{ width: `${pct}%` }} />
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

function Result({ sync, onClose }: { sync: SyncState; onClose: () => void }) {
  const o = sync.outcome;
  const failed = o?.failed.length ?? 0;
  const sent = o ? o.copied + o.adopted + o.replaced : 0;
  return (
    <>
      {sync.error ? (
        <Message error>{sync.error}</Message>
      ) : o?.cancelled ? (
        <div className="v16" style={{ gap: 8 }}>
          <h3 className="t-head">{t.syncCanceled}</h3>
          <span className="t-sub tnum">{t.transferredOf(count(sync.finished), count(sync.totalTracks))}</span>
        </div>
      ) : failed > 0 ? (
        <div className="v16" style={{ gap: 8 }}>
          <Message error sub={t.othersSent(sent)}>{t.couldntSend(failed)}</Message>
          <ul className="v16" style={{ gap: 4 }}>
            {o!.failed.slice(0, 5).map(([p, e]) => (
              <li key={p} className="t-sub" style={{ wordBreak: "break-all" }}>{p}：{e}</li>
            ))}
          </ul>
        </div>
      ) : (
        <div className="v16" style={{ gap: 16 }}>
          <div className="v16" style={{ gap: 4 }}>
            <h3 className="t-head">{t.syncComplete}</h3>
            {sync.endedAt && <span className="t-sub">{when(sync.endedAt)}</span>}
          </div>
          <span>
            <span className="n-hero">{count(sent)}</span>
            <span className="t-sub"> {t.songsAdded}</span>
          </span>
          {o && o.encoded > 0 && (
            <div className="kv tnum">
              <span>{t.converted}</span>
              <span>{t.songsN(count(o.encoded))}</span>
            </div>
          )}
        </div>
      )}
      <div className="c-acts">
        <Button kind="primary" large onClick={onClose}>{t.close}</Button>
      </div>
    </>
  );
}
