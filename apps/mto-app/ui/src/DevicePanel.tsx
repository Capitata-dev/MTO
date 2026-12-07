// 右のパネル：選んだ機器。容量、同期の対象、次回の同期、同期のボタン。
import { useState } from "react";
import type { DeviceStatus, DeviceView } from "./api";
import { bytesParts, bytesText, count, when } from "./format";
import { Button, Icon, IconButton, Message } from "./ui";
import { kindIcon, kindLabel, t } from "./text";

/** 容量の帯の CSS 変数。ほかのファイル · MTO の曲 · 次回の同期で追加 · 空き。 */
export function barVars(total: number, other: number, mto: number, adding: number): React.CSSProperties {
  const p = (b: number) => (total > 0 ? Math.min(100, Math.max(0, (b / total) * 100)) : 0);
  const a = p(other);
  const b = Math.min(100, a + p(mto));
  const c = Math.min(100 - b, p(adding));
  const cx = c >= 100 ? 0 : (b / (100 - c)) * 100;
  return { "--a": `${a}%`, "--b": `${b}%`, "--c": `${c}%`, "--cx": `${cx}%` } as React.CSSProperties;
}

export function DeviceHead({ device, disabled, onEdit }: { device: DeviceView; disabled?: boolean; onEdit: () => void }) {
  const s = device.settings;
  const kind = s ? kindLabel[s.kind][0] : t.notSetUp;
  return (
    <div className="h8" style={{ justifyContent: "space-between", alignItems: "flex-start" }}>
      <div className="h8" style={{ minWidth: 0, paddingTop: 4 }}>
        <span className="dim" role="img" aria-label={kind} title={kind}>
          <Icon name={s ? kindIcon[s.kind] : "devices"} />
        </span>
        <h2 className={device.connected ? "t-head ellipsis" : "t-head ellipsis dim"}>{s?.name ?? device.info?.device_name ?? ""}</h2>
        {!device.connected && <span className="t-sub mute" style={{ whiteSpace: "nowrap" }}>{t.notConnected}</span>}
      </div>
      {s && <IconButton icon="tune" label={t.deviceSettings} disabled={disabled} onClick={onEdit} />}
    </div>
  );
}

export function DevicePanel(props: {
  device: DeviceView;
  status: DeviceStatus | null;
  statusError: string | null;
  busy: boolean;
  onSync: (skipEncode?: boolean) => void;
  onEdit: () => void;
  onSettings: () => void;
}) {
  const { device, status } = props;
  const [showBreakdown, setShowBreakdown] = useState(false);
  const [review, setReview] = useState(false);
  const s = device.settings;
  const name = s?.name ?? device.info?.device_name ?? "";

  // 登録していない機器
  if (!s) {
    return (
      <aside className="panel" aria-label={name}>
        <DeviceHead device={device} onEdit={props.onEdit} />
        <div className="c-state c-center">
          <Icon name="devices" size={40} />
          <span className="t-head">{t.notSetUp}</span>
          <Button kind="primary" onClick={props.onEdit}>{t.setUp}</Button>
        </div>
      </aside>
    );
  }

  const scopeText = s.scope.kind === "all" ? t.itemsAll : s.scope.albums.length ? t.itemsAlbums(s.scope.albums.length) : t.itemsNone;
  const scopeRow = (
    <div className="v16" style={{ gap: 6, paddingTop: 8 }}>
      <span className="t-sub">{t.syncItems}</span>
      <span className="t-body">{scopeText}</span>
    </div>
  );
  const last = s.last_sync ? <span className="t-sub mute" style={{ textAlign: "center" }}>{t.lastSynced(when(s.last_sync.at))}</span> : null;

  // つながっていない機器
  if (!device.connected) {
    return (
      <aside className="panel" aria-label={name}>
        <DeviceHead device={device} onEdit={props.onEdit} />
        <div className="c-state" style={{ padding: "24px 0" }}>
          <Icon name="usb_off" size={40} />
          <span className="t-head">{t.notConnectedHead}</span>
          <span className="t-sub">{t.notConnectedSub}</span>
        </div>
        {scopeRow}
        <div className="c-acts">
          <Button kind="primary" large icon="sync" disabled>{t.sync}</Button>
        </div>
        {last}
      </aside>
    );
  }

  const total = device.info?.total_bytes ?? 0;
  const free = device.info?.free_bytes ?? 0;
  const mto = status?.mto_bytes ?? 0;
  const other = status?.other_bytes ?? Math.max(0, total - free - mto);
  const next = status?.next_bytes ?? 0;
  const freeAfter = free - next;
  const overflow = freeAfter < 0 ? -freeAfter : 0;
  const [freeN, freeU] = bytesParts(free);
  const noFfmpeg = !!status?.ffmpeg_missing && status.to_encode > 0;
  const canSync = !props.busy && !!status && status.next_tracks > 0 && overflow === 0 && !noFfmpeg;

  return (
    <aside className="panel" aria-label={name}>
      <DeviceHead device={device} disabled={props.busy} onEdit={props.onEdit} />

      {total > 0 && (
        <div className="v16" style={{ gap: 10 }}>
          <span className="h8" style={{ alignItems: "baseline", justifyContent: "space-between" }}>
            <span>
              <span className="n-hero" style={{ "--em": freeN.length * 0.6 } as React.CSSProperties}>{freeN}</span>
              <span className="t-sub"> {t.free(freeU)}</span>
            </span>
            {next > 0 && <span className="t-sub tnum">{t.afterSync(bytesText(Math.max(0, freeAfter)))}</span>}
          </span>
          <div
            className="c-bar"
            role="img"
            aria-label={t.barLabel(bytesText(other), bytesText(mto), bytesText(next), bytesText(Math.max(0, freeAfter)), bytesText(total))}
            style={barVars(total, other, mto, next)}
          />
          <button type="button" className="c-disc" aria-expanded={showBreakdown} style={{ alignSelf: "flex-start", height: 24 }} onClick={() => setShowBreakdown((v) => !v)}>
            <Icon name={showBreakdown ? "expand_less" : "expand_more"} />
            {t.breakdown}
          </button>
          {showBreakdown && (
            <div className="kv tnum">
              <span>{t.otherFiles}</span><span>{bytesText(other)}</span>
              <span>{t.mtoSongs}</span><span>{bytesText(mto)}</span>
              <span>{t.adding}</span><span>{bytesText(next)}</span>
              <span>{t.freeAfter}</span><span>{bytesText(Math.max(0, freeAfter))}</span>
              <span>{t.capacity}</span><span>{bytesText(total)}</span>
            </div>
          )}
        </div>
      )}

      {overflow > 0 && (
        <Message error sub={<span className="tnum">{t.needsSpaceSub(bytesText(next), bytesText(free))}</span>}>{t.needsSpace(bytesText(overflow))}</Message>
      )}
      {status?.ffmpeg_missing && (
        <div className="v16" style={{ gap: 8 }}>
          <Message error sub={t.noFfmpegSub(status.to_encode)}>{t.noFfmpeg}</Message>
          <span className="t-sub">{t.noFfmpegHint}</span>
          <Button className="w1" onClick={props.onSettings}>{t.locateFfmpeg}</Button>
        </div>
      )}
      {props.statusError && <Message error>{props.statusError}</Message>}

      {scopeRow}

      {status && (
        <div className="v16" style={{ gap: 6, paddingTop: 8 }}>
          <span className="t-sub">{t.nextSync}</span>
          <span className="t-body tnum">{status.next_tracks > 0 ? t.nextValue(count(status.next_tracks), bytesText(next)) : t.nothingToSync}</span>
          {review && (
            <div className="v16" style={{ gap: 4, paddingTop: 4 }}>
              {status.to_encode > 0 && <span className="t-sub">{t.willConvert(status.to_encode)}</span>}
              {status.conflicts.length > 0 && <span className="t-sub">{t.conflicts(status.conflicts.length)}</span>}
              {status.orphans > 0 && <span className="t-sub">{t.orphans(status.orphans)}</span>}
            </div>
          )}
        </div>
      )}

      <div className="c-acts">
        {noFfmpeg && status.next_tracks > status.to_encode ? (
          <Button kind="primary" large icon="sync" disabled={props.busy || overflow > 0} onClick={() => props.onSync(true)}>{t.syncWithoutConvert}</Button>
        ) : (
          <Button kind="primary" large icon="sync" disabled={!canSync} onClick={() => props.onSync()}>{t.sync}</Button>
        )}
        {status && <Button kind="text" onClick={() => setReview((v) => !v)}>{t.reviewSync}</Button>}
      </div>
      {last}
    </aside>
  );
}
