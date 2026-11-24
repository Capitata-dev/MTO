// 右の欄: 選んだ機器。容量の内訳、設定、次の同期、同期のボタン。
import { useState } from "react";
import { bytesParts, bytesText, type DeviceStatus, type DeviceView, type LibraryView } from "./api";
import { IconError, IconPlus } from "./icons";
import { infoEncodingLabel, kindLabel, presetLabel, t, whenText } from "./text";

function Big({ bytes, size = 48 }: { bytes: number; size?: number }) {
  const [n, u] = bytesParts(bytes);
  return (
    <span style={{ display: "inline-flex", alignItems: "baseline", gap: 6 }}>
      <span className="n" style={{ fontSize: size, fontWeight: 200, lineHeight: 1 }}>{n}</span>
      <span className="n sub">{u}</span>
    </span>
  );
}

export function DevicePanel(props: {
  device: DeviceView | null;
  status: DeviceStatus | null;
  statusError: string | null;
  library: LibraryView | null;
  onSync: () => void;
  onEdit: () => void;
}) {
  const { device, status } = props;
  const [showDetails, setShowDetails] = useState(false);
  if (!device) return <aside className="panel" />;

  const s = device.settings;
  const name = s?.name ?? device.info?.device_name ?? "";
  const seen = s?.last_seen;
  const total = device.info?.total_bytes ?? seen?.total_bytes ?? 0;
  const free = device.info?.free_bytes ?? seen?.free_bytes ?? 0;
  const mto = status?.mto_bytes ?? seen?.mto_bytes ?? 0;
  const other = status?.other_bytes ?? Math.max(0, total - free - mto);
  const next = status?.next_bytes ?? 0;
  const freeAfter = free - next;
  const overflow = freeAfter < 0 ? -freeAfter : 0;
  const pct = (b: number) => (total > 0 ? `${Math.min(100, (b / total) * 100)}%` : "0%");
  const transport = device.info?.transport ?? seen?.transport;
  const kind = s ? kindLabel[s.kind][0] : "";
  const sub = [device.connected ? t.connected : t.disconnected, kind, transport === "mtp" ? "MTP" : transport === "drive" ? "USB" : null]
    .filter(Boolean)
    .join(" · ");
  const scopeText = !s ? "" : s.scope.kind === "all" ? t.scopeAll : t.scopeAlbums(s.scope.albums.length);
  const canSync = device.connected && !!s && !!status && status.next_tracks > 0 && overflow === 0;

  return (
    <aside className="panel" aria-label={name}>
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <span style={{ fontSize: 24, fontWeight: 400 }}>{name}</span>
        <span className="sub">{sub}</span>
      </div>

      {total > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <span className="label">STORAGE</span>
          <span style={{ display: "flex", alignItems: "baseline", gap: 8 }}>
            <Big bytes={free} />
            <span className="sub">{t.free}</span>
            <span style={{ flex: 1 }} />
            {next > 0 && <span className="sub">{t.afterSync} <span className="n">{bytesText(Math.max(0, freeAfter))}</span></span>}
          </span>
          <div className="bar" role="img" aria-label={`${t.otherFiles} ${bytesText(other)}, ${t.mtoSongs} ${bytesText(mto)}, ${t.nextAdds} ${bytesText(next)}`}>
            <div className="other-fill" style={{ width: pct(other) }} />
            <div style={{ width: pct(mto), background: "var(--silver)" }} />
            {next > 0 && <div className="holo" style={{ width: pct(Math.min(next, free)) }} />}
            {overflow > 0 && <div style={{ width: 2, marginLeft: -2, background: "var(--error)" }} />}
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "12px 1fr max-content", gap: "8px 10px", alignItems: "center", fontSize: 12, color: "var(--text-2)" }}>
            <span className="swatch other-fill" /><span>{t.otherFiles}</span><span className="n" style={{ color: "var(--text)" }}>{bytesText(other)}</span>
            <span className="swatch" style={{ background: "var(--silver)" }} /><span>{t.mtoSongs}</span><span className="n" style={{ color: "var(--text)" }}>{bytesText(mto)}</span>
            <span className="swatch holo-still" /><span>{t.nextAdds}</span><span className="n" style={{ color: "var(--text)" }}>{bytesText(next)}</span>
            <span className="swatch" style={{ boxShadow: "inset 0 0 0 1px #4f535a" }} /><span>{t.freeAfter}</span><span className="n" style={{ color: "var(--text)" }}>{bytesText(Math.max(0, freeAfter))}</span>
          </div>
          {overflow > 0 && (
            <span className="message" style={{ color: "var(--text)" }}>
              <IconError />
              {t.notEnough(bytesText(overflow))}
            </span>
          )}
        </div>
      )}

      {s && (
        <dl style={{ margin: 0, display: "grid", gridTemplateColumns: "88px 1fr", gap: "14px 12px", fontSize: 13 }}>
          <dt className="sub" style={{ fontSize: 13 }}>{t.preset}</dt><dd style={{ margin: 0 }}>{presetLabel[s.preset][0]}</dd>
          <dt className="sub" style={{ fontSize: 13 }}>{t.scope}</dt><dd style={{ margin: 0 }}>{scopeText}</dd>
          <dt className="sub" style={{ fontSize: 13 }}>{t.folder}</dt><dd style={{ margin: 0 }}>{s.music_dir || t.topLevel}</dd>
          <dt className="sub" style={{ fontSize: 13 }}>{t.deleteRule}</dt><dd style={{ margin: 0 }}>{t.dontDelete}</dd>
        </dl>
      )}

      {s && device.connected && status && (
        <div style={{ borderTop: "1px solid var(--line)", paddingTop: 24, display: "flex", flexDirection: "column", gap: 10 }}>
          <span style={{ fontSize: 14, fontWeight: 400 }}>{t.nextSync}</span>
          <span style={{ display: "flex", alignItems: "baseline", gap: 6 }}>
            <span className="n" style={{ fontSize: 40, fontWeight: 200, lineHeight: 1 }}>{status.next_tracks}</span>
            <span className="sub" style={{ fontSize: 13 }}>{t.toSend}</span>
            <span style={{ flex: 1 }} />
            <span className="sub">{t.alreadyIn(status.mto_tracks)}</span>
          </span>
          {showDetails && (
            <div style={{ display: "flex", flexDirection: "column", gap: 8, fontSize: 12, lineHeight: 1.7, color: "var(--text-2)" }}>
              {status.to_encode > 0 && <span>{t.willConvert(status.to_encode)}</span>}
              {status.conflicts.length > 0 && <span>{t.conflicts(status.conflicts.length)}</span>}
              {status.orphans > 0 && <span>{t.orphans(status.orphans)}</span>}
              <span>{t.infoEncoding}: {infoEncodingLabel[s.info_encoding]}</span>
            </div>
          )}
          {status.ffmpeg_missing && (
            <span className="message"><IconError />{t.ffmpegMissing}</span>
          )}
        </div>
      )}

      {props.statusError && <span className="message"><IconError />{props.statusError}</span>}
      {s && !device.connected && <span className="sub" style={{ lineHeight: 1.7 }}>{t.notConnectedHint}</span>}

      <div style={{ flex: 1 }} />
      <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        {s ? (
          <>
            <button className="btn-primary" disabled={!canSync} onClick={props.onSync}>{t.sync}</button>
            {device.connected && <button className="btn" onClick={() => setShowDetails((v) => !v)}>{t.checkSend}</button>}
            <button className="btn-text" onClick={props.onEdit}>{t.edit}</button>
          </>
        ) : (
          <button className="btn-primary" onClick={props.onEdit} style={{ display: "flex", alignItems: "center", justifyContent: "center", gap: 10 }}>
            <IconPlus color="#0B0B0D" />
            {t.register}
          </button>
        )}
      </div>
      {s?.last_sync && <span className="sub">{t.lastSync(whenText(s.last_sync.at), s.last_sync.copied)}</span>}
    </aside>
  );
}
