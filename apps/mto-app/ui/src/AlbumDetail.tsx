// アルバムの詳細：ジャケットと情報、機器ごとの同期、曲の一覧（選んだ機器での状態の列つき）。
import { useEffect, useState } from "react";
import { api, type AlbumDetail as Detail, type AlbumView, type DeviceStatus, type DeviceView, type TrackPlan } from "./api";
import { bytesText, count, dateText, duration } from "./format";
import { albumState, Cover } from "./Library";
import { Button, Icon, Message } from "./ui";
import { kindIcon, t } from "./text";

export function AlbumDetail(props: {
  album: AlbumView;
  cover: string | null | undefined;
  devices: DeviceView[];
  current: DeviceView | null;
  status: DeviceStatus | null;
  busy: boolean;
  onBack: () => void;
  onOpenArtist?: (name: string) => void;
  onToggle: (deviceId: string, key: string, include: boolean) => void;
  /** 右クリック（メニューキー）と Alt+Enter（プロパティ）。曲は id、アルバムは null。 */
  onMenu: (e: React.MouseEvent, trackId: string | null, title: string) => void;
  onProps: (trackId: string | null, title: string) => void;
  /** 曲をダブルクリック（Enter）したとき。アルバムの曲順で、その曲から再生する。 */
  onPlay: (index: number) => void;
  playingId: string | null;
}) {
  const { album, current } = props;
  const [detail, setDetail] = useState<Detail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [plan, setPlan] = useState<Record<string, TrackPlan> | null>(null);

  useEffect(() => {
    setDetail(null);
    setError(null);
    api.albumDetail(album.key).then(setDetail, (e) => setError(String(e)));
  }, [album.key]);

  // 選んだ機器がつながっていれば、曲ごとの状態を調べる。同期の対象が変わったら調べ直す。
  const planKey = current?.connected && current.id && current.info && current.settings ? `${current.id}|${JSON.stringify(current.settings.scope)}|${props.status ? 1 : 0}` : null;
  useEffect(() => {
    setPlan(null);
    if (!planKey || !current?.id || !current.info || props.busy) return;
    let stop = false;
    api.albumPlan(album.key, current.info.target, current.id).then(
      (p) => !stop && setPlan(p),
      () => !stop && setPlan(null),
    );
    return () => {
      stop = true;
    };
  }, [album.key, planKey, props.busy]); // eslint-disable-line react-hooks/exhaustive-deps

  const registered = props.devices.filter((d) => d.settings && d.id);
  const meta = [album.year, album.genre, t.songsN(count(album.tracks)), t.minutes(count(Math.round(album.duration_ms / 60000)))].filter(Boolean).join(" · ");
  const showDeviceCol = !!(current?.settings && current.connected);

  return (
    <main className="main">
      <div className="h8" style={{ height: 32 }}>
        <Button kind="text" icon="arrow_back" className="back" onClick={props.onBack}>{t.albums}</Button>
      </div>

      <section className="detail-head" aria-label={t.albumInfo}>
        <div
          data-cover
          tabIndex={0}
          aria-label={album.title}
          onContextMenu={(e) => {
            e.preventDefault();
            props.onMenu(e, null, album.title);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && e.altKey) {
              e.preventDefault();
              props.onProps(null, album.title);
            }
          }}
        >
          <Cover url={props.cover} title={album.title} size={240} />
        </div>
        <div className="v16" style={{ gap: 20, minWidth: 0 }}>
          <div className="v16" style={{ gap: 4 }}>
            <h1 className="t-title">{album.title}</h1>
            <button type="button" className="t-body dim lnk" onClick={() => props.onOpenArtist?.(album.artist)}>{album.artist}</button>
            <span className="t-sub mute tnum">{meta}</span>
          </div>
          <dl className="kvd">
            <dt>{t.format}</dt>
            <dd>{detail ? detail.formats.join("、") : "…"}</dd>
            <dt>{t.size}</dt>
            <dd className="tnum">{bytesText(album.bytes)}</dd>
            {album.added && (
              <>
                <dt>{t.dateAdded}</dt>
                <dd>{dateText(album.added)}</dd>
              </>
            )}
            <dt>{t.location}</dt>
            <dd style={{ wordBreak: "break-all", userSelect: "text" }}>{detail?.location ?? "…"}</dd>
          </dl>
          {registered.length > 0 && (
            <div className="h8" style={{ flexWrap: "wrap", gap: "4px 8px" }} role="group" aria-label={t.syncByDevice}>
              {registered.map((d) => {
                const s = albumState(album.key, d, d === current ? props.status : null);
                const included = s === "in" || s === "add";
                const label = s === "in" || s === "kept" ? t.filterSynced : s === "add" ? t.filterAdding : t.filterNotSynced;
                return (
                  <button
                    key={d.id}
                    type="button"
                    className="chip"
                    aria-pressed={included}
                    title={label}
                    aria-label={`${d.settings!.name}：${label}`}
                    disabled={props.busy}
                    onClick={() => props.onToggle(d.id!, album.key, !included)}
                  >
                    <Icon name={s === "in" || s === "kept" ? "check" : s === "add" ? "add" : "remove"} size={16} />
                    <Icon name={kindIcon[d.settings!.kind]} size={16} />
                    {d.settings!.name}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </section>

      {error && <Message error>{error}</Message>}

      <section aria-label={t.songsTable} style={{ minWidth: 0, display: "flex", flexDirection: "column" }}>
        <div className="trow hd">
          <span className="r">{t.colNo}</span>
          <span>{t.colTitle}</span>
          <span>{t.colArtist}</span>
          <span className="r">{t.colTime}</span>
          <span className="ellipsis">{showDeviceCol ? current!.settings!.name : ""}</span>
        </div>
        {detail?.tracks.map((tr, i) => {
          const p = plan?.[tr.id];
          return (
            <div
              key={tr.id}
              className="trow"
              tabIndex={0}
              draggable
              onDragStart={(e) => {
                e.dataTransfer.setData("text/x-mto-song", tr.id);
                e.dataTransfer.effectAllowed = "copy";
              }}
              aria-current={tr.id === props.playingId ? "true" : undefined}
              onDoubleClick={() => props.onPlay(i)}
              onContextMenu={(e) => {
                e.preventDefault();
                props.onMenu(e, tr.id, tr.title);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && e.altKey) {
                  e.preventDefault();
                  props.onProps(tr.id, tr.title);
                } else if (e.key === "Enter") {
                  e.preventDefault();
                  props.onPlay(i);
                }
              }}
            >
              <span className="tnum r mute">{tr.no ?? ""}</span>
              <span className="ellipsis" title={tr.title}>{tr.title}</span>
              <span className="ellipsis dim" title={tr.artist ?? ""}>{tr.artist ?? ""}</span>
              <span className="tnum r dim">{duration(tr.duration_ms / 1000)}</span>
              <span className="t-sub h8" style={{ gap: 6, color: "var(--silver)" }}>
                {showDeviceCol && plan && <TrackState plan={p} format={tr.format} />}
              </span>
            </div>
          );
        })}
      </section>
    </main>
  );
}

function TrackState({ plan, format }: { plan: TrackPlan | undefined; format: string }) {
  if (!plan)
    return (
      <span className="mute" role="img" aria-label={t.filterNotSynced} title={t.filterNotSynced}>
        <Icon name="remove" size={16} />
      </span>
    );
  if (plan.state === "in")
    return (
      <span role="img" aria-label={t.filterSynced} title={t.filterSynced}>
        <Icon name="check" size={16} />
      </span>
    );
  if (plan.state === "conflict")
    return (
      <span className="err" role="img" aria-label={t.trackConflict} title={t.trackConflict}>
        <Icon name="error" size={16} />
      </span>
    );
  const label = t.trackAdding(plan.convert ?? format);
  return (
    <span className="h8" style={{ gap: 6 }} title={label}>
      <span role="img" aria-label={label}>
        <Icon name="add" size={16} />
      </span>
      {plan.convert && <span className="tnum">→ {plan.convert}</span>}
    </span>
  );
}
