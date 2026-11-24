// 同期中の画面。中央に送るアルバムの一覧、右に大きな進み具合。
import { bytesParts, type Outcome, type SyncAlbumRow } from "./api";
import { IconDone, IconError, IconSending, IconWaiting } from "./icons";
import { t } from "./text";

export interface SyncState {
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
}

export function SyncMain({ sync }: { sync: SyncState }) {
  const [a, n, b] = t.nowSyncingTitle(sync.deviceName, sync.albums.length);
  return (
    <main className="main" style={{ padding: "32px 48px" }}>
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <span className="label">NOW SYNCING</span>
        <span style={{ fontSize: 24, fontWeight: 400 }}>
          {a}<span className="n" style={{ fontSize: 30, fontWeight: 300 }}>{n}</span>{b}
        </span>
      </div>
      <ul style={{ margin: 0, padding: 0, listStyle: "none", borderTop: "1px solid var(--line)" }}>
        {sync.albums.map((r) => {
          const done = (sync.doneByAlbum[r.key] ?? 0) >= r.tracks;
          const active = !done && sync.currentAlbum === r.key && !sync.outcome;
          return (
            <li key={r.key} style={{ display: "grid", gridTemplateColumns: "1fr 200px 110px", alignItems: "center", gap: 20, minHeight: 72, borderBottom: "1px solid var(--line)" }}>
              <span style={{ display: "flex", flexDirection: "column", gap: 4, minWidth: 0 }}>
                <span style={{ fontSize: 14, fontWeight: 400, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>{r.title}</span>
                <span className="sub">{r.artist} · <span className="n">{r.tracks}</span>{t.songs}</span>
              </span>
              <span className="sub">{r.convert ? t.convertTo(r.convert) : t.asIs}</span>
              <span style={{ display: "flex", alignItems: "center", gap: 10, fontSize: 13, color: done || active ? "var(--text)" : "var(--text-2)" }}>
                {done ? <IconDone /> : active ? <IconSending /> : <IconWaiting />}
                {done ? t.done : active ? t.sending : t.waiting}
              </span>
            </li>
          );
        })}
      </ul>
    </main>
  );
}

export function SyncPanel({ sync, onCancel, onClose }: { sync: SyncState; onCancel: () => void; onClose: () => void }) {
  const pct = sync.totalTracks ? Math.round((sync.finished / sync.totalTracks) * 100) : 0;
  const [doneN, doneU] = bytesParts(sync.bytesDone);
  const [totN, totU] = bytesParts(sync.totalBytes);
  const ended = !!sync.outcome || !!sync.error;
  return (
    <aside className="panel">
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <span style={{ fontSize: 24, fontWeight: 400 }}>{sync.deviceName}</span>
        <span className="sub">{ended ? t.done : t.syncingShort}</span>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
        <span style={{ display: "flex", alignItems: "baseline" }}>
          <span className="n" style={{ fontSize: 112, fontWeight: 200, lineHeight: 0.9, letterSpacing: "-0.02em" }}>{pct}</span>
          <span className="n sub" style={{ fontSize: 28, fontWeight: 200 }}>%</span>
        </span>
        <div className="bar" role="progressbar" aria-valuemin={0} aria-valuemax={sync.totalTracks} aria-valuenow={sync.finished}>
          <div className={ended ? "" : "holo"} style={{ width: `${pct}%`, background: ended ? "var(--silver)" : undefined }} />
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr max-content", gap: 12, alignItems: "baseline", fontSize: 13 }}>
          <span className="sub" style={{ fontSize: 13 }}>{t.sentSongs}</span>
          <span><span className="n" style={{ fontSize: 26, fontWeight: 300 }}>{sync.finished}</span><span className="n sub"> / {sync.totalTracks}</span></span>
          <span className="sub" style={{ fontSize: 13 }}>{t.sentBytes}</span>
          <span><span className="n" style={{ fontSize: 26, fontWeight: 300 }}>{doneN}</span><span className="n sub"> {doneU} / {totN} {totU}</span></span>
        </div>
      </div>

      {!ended && sync.currentTitle && (
        <div style={{ borderTop: "1px solid var(--line)", paddingTop: 24, display: "flex", flexDirection: "column", gap: 8 }}>
          <span style={{ fontSize: 14, fontWeight: 400 }}>{t.now}</span>
          <span style={{ fontSize: 13 }}>{sync.currentTitle}</span>
          {sync.encoding && <span className="sub">{t.converting(sync.encoding)}</span>}
        </div>
      )}

      {sync.outcome && (
        <div style={{ display: "flex", flexDirection: "column", gap: 10, fontSize: 13, lineHeight: 1.7 }}>
          <span>{sync.outcome.cancelled ? t.cancelled(sync.outcome.copied) : t.finished(sync.outcome.copied, sync.outcome.encoded)}</span>
          {sync.outcome.failed.length > 0 && (
            <span className="message"><IconError />{t.failedSongs(sync.outcome.failed.length)}</span>
          )}
          {sync.outcome.failed.slice(0, 5).map(([p, e]) => (
            <span key={p} className="sub" style={{ wordBreak: "break-all" }}>{p}: {e}</span>
          ))}
        </div>
      )}
      {sync.error && <span className="message"><IconError />{sync.error}</span>}

      <div style={{ flex: 1 }} />
      {ended ? (
        <button className="btn-primary" onClick={onClose}>{t.close}</button>
      ) : (
        <>
          <button className="btn" onClick={onCancel}>{t.cancel}</button>
          <span className="sub" style={{ lineHeight: 1.8 }}>{t.cancelNote}</span>
        </>
      )}
    </aside>
  );
}
