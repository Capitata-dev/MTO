// 右半分：選んだ機器。名前と最終同期、容量、自動更新プレイリスト・アルバムの列、同期のボタン。
// デザイン案の NewDevice / NewTwoDevices / NewSyncDone の板と同じ。
import { Strip } from "./Strip";
import { useEffect, useState } from "react";
import { api, type AlbumView, type DeviceOnlyAlbum, type DeviceStatus, type DeviceView, type Settings, type PlaylistSummary, type SongRow } from "./api";
import { bytesParts, bytesText, count, when } from "./format";
import { Button, Icon, Message, RollNum, Seg } from "./ui";
import { kindIcon, kindLabel, t } from "./text";
import { useDropTarget } from "./drag";
import { ImportDialog } from "./ImportDialog";
import { PlaylistRows } from "./SyncView";

/** 容量の帯の CSS 変数。ほかのファイル · MTO の曲 · 次回の同期で追加 · 空き。 */
export function barVars(total: number, other: number, mto: number, adding: number): React.CSSProperties {
  const p = (b: number) => (total > 0 ? Math.min(100, Math.max(0, (b / total) * 100)) : 0);
  const a = p(other);
  const b = Math.min(100, a + p(mto));
  const c = Math.min(100 - b, p(adding));
  const cx = c >= 100 ? 0 : (b / (100 - c)) * 100;
  return { "--a": `${a}%`, "--b": `${b}%`, "--c": `${c}%`, "--cx": `${cx}%` } as React.CSSProperties;
}

/** 機器名と、その下の状態の1行。右に機器の設定。 */
export function DeviceHead({ device, state, disabled, onEdit }: { device: DeviceView; state?: React.ReactNode; disabled?: boolean; onEdit: () => void }) {
  const s = device.settings;
  const kind = s ? kindLabel[s.kind][0] : t.notSetUp;
  const last = s?.last_sync ? t.lastSyncAt(when(s.last_sync.at)) : null;
  const line = state ?? (!device.connected ? t.notConnected : last);
  return (
    <div className="dvh">
      <span className="dim kd" role="img" aria-label={kind} title={kind}>
        <Icon name={s ? kindIcon[s.kind] : "devices"} size={28} />
      </span>
      <div style={{ flex: 1, minWidth: 0 }}>
        <h2 className={device.connected ? "nm" : "nm dim"}>{s?.name ?? device.info?.device_name ?? ""}</h2>
        {line && <div className="st"><span className="t-sub tnum">{line}</span></div>}
      </div>
      {s && (
        <button type="button" className="c-btn icon dim2" aria-label={t.deviceSettings} title={t.deviceSettings} disabled={disabled} onClick={onEdit}>
          <Icon name="tune" />
        </button>
      )}
    </div>
  );
}

export interface DevicePanelProps {
  device: DeviceView;
  /** ライブラリのフォルダー（取り込み先）。 */
  library: string | null;
  /** PC にないアルバムの右クリック（open で取り込みのダイアログを開く）。 */
  onOnlyMenu: (e: React.MouseEvent, open: () => void) => void;
  /** 取り込みが済んだ（新しい設定）。 */
  onImported: (s: Settings) => void;
  status: DeviceStatus | null;
  statusError: string | null;
  busy: boolean;
  albums: AlbumView[];
  playlists: PlaylistSummary[] | null;
  covers: Record<string, string | null>;
  /** 同期が終わったときのカード（同期完了・うまくいかなかったとき）。機器名の下に差し込む。 */
  result?: React.ReactNode;
  /** 機器名の下の1行を差し替える（同期を止めました など）。 */
  state?: string;
  onLocateFfmpeg: () => void;
  onSync: (skipEncode?: boolean) => void;
  onEdit: () => void;
  onSettings: () => void;
  onOpenAlbum: (key: string) => void;
  onAlbumMenu: (e: React.MouseEvent, key: string) => void;
  onSeeAll: (keys: string[]) => void;
  onAddAlbum: (key: string) => void;
  onAddAuto: (e: React.MouseEvent) => void;
  onAutoMenu: (e: React.MouseEvent, p: PlaylistSummary) => void;
  /** 機器に 1 曲ずつ入れた曲の右クリック。 */
  onSongMenu: (e: React.MouseEvent, id: string) => void;
  onOpenAuto: (p: PlaylistSummary) => void;
  /** ライブラリの曲（「楽曲」の列に出す曲を引く）。 */
  songs: SongRow[] | null;
  onAddSong: (id: string) => void;
  onRemoveAlbum: (key: string) => void;
  onRemoveSong: (id: string) => void;
  onRemoveAuto: (id: string) => void;
  /** 同期の内容を確認しているとき（同期の前に出す）。 */
  preview?: boolean;
  onCancelPreview?: () => void;
}

type ContentsTab = "albums" | "songs" | "autos";

/** 機器に入れるプレイリスト（機器の設定の並び）。 */
export function deviceLists(device: DeviceView, playlists: PlaylistSummary[] | null): PlaylistSummary[] {
  return (device.settings?.playlists ?? []).map((id) => playlists?.find((x) => x.id === id)).filter((x): x is PlaylistSummary => !!x);
}

export function DevicePanel(props: DevicePanelProps) {
  const { device, status } = props;
  const s = device.settings;
  /** 機器の中身（すべて見る）を開いているとき。 */
  const [contents, setContents] = useState<ContentsTab | null>(null);
  // 機器にあって PC にないアルバム。null は探している途中。
  const [only, setOnly] = useState<DeviceOnlyAlbum[] | null>(null);
  // 機器の中を読み取れなかったときの理由（0 件と見分けるため、欄に出す）。
  const [onlyError, setOnlyError] = useState<string | null>(null);
  const [importing, setImporting] = useState<string[] | null>(null);
  const target = device.connected && s ? device.info?.target : undefined;
  useEffect(() => {
    if (!target || !device.id) return;
    let live = true;
    setOnly(null);
    setOnlyError(null);
    api.deviceOnlyAlbums(target, device.id).then(
      (a) => live && setOnly(a),
      (e) => {
        if (!live) return;
        setOnly([]);
        setOnlyError(String(e));
      },
    );
    return () => {
      live = false;
    };
  }, [target, device.id]);
  const importDialog = importing && only && target && device.id && (
    <ImportDialog
      albums={only}
      picked={importing}
      library={props.library}
      onClose={() => setImporting(null)}
      onImport={async (keys) => {
        const st = await api.importFromDevice(target, device.id!, keys);
        setImporting(null);
        setOnly((o) => (o ?? []).filter((a) => !keys.includes(a.key)));
        props.onImported(st);
      }}
    />
  );
  // 欄のどこに落としても入れる（同期の内容や「すべて見る」を出しているときも）。
  // アルバムは「選んだアルバム」の機器だけ（「すべてのアルバム」ならもう入っている）。
  const [dropRef, over] = useDropTarget<HTMLDivElement>(
    (d) => !!s && ((d.kind === "album" && s.scope.kind === "albums") || d.kind === "song"),
    (d) => {
      if (d.kind === "album") props.onAddAlbum(d.key);
      else if (d.kind === "song") props.onAddSong(d.id);
    },
  );
  const dvClass = over ? "dv over" : "dv";

  // 登録していない機器
  if (!s) {
    return (
      <div className="dv">
        <DeviceHead device={device} onEdit={props.onEdit} />
        <div className="c-state c-center">
          <Icon name="devices" size={40} />
          <span className="t-head">{t.notSetUp}</span>
          <Button kind="primary" onClick={props.onEdit}>{t.setUp}</Button>
        </div>
      </div>
    );
  }

  const total = device.info?.total_bytes ?? 0;
  const free = device.info?.free_bytes ?? 0;
  const mto = status?.mto_bytes ?? 0;
  const other = status?.other_bytes ?? Math.max(0, total - free - mto);
  const next = status?.next_bytes ?? 0;
  const removeN = status?.remove_tracks ?? 0;
  const freeAfter = free - next + (status?.remove_bytes ?? 0);
  const overflow = device.connected && freeAfter < 0 ? -freeAfter : 0;
  const [freeN, freeU] = bytesParts(free);
  const noFfmpeg = !!status?.ffmpeg_missing && status.to_encode > 0;
  const listsN = status?.playlists_pending ?? 0;
  const limitOver = device.connected ? (status?.limit_over ?? 0) : 0;
  const canSync = device.connected && !props.busy && !!status && (status.next_tracks > 0 || removeN > 0 || listsN > 0) && overflow === 0 && limitOver === 0 && !noFfmpeg;

  if (contents && s) return <DeviceContents {...props} tab={contents} onTab={setContents} onBack={() => setContents(null)} dropRef={dropRef} dvClass={dvClass} />;

  if (props.preview && status && device.connected) {
    const adding = status.adding ?? [];
    const removing = status.removing ?? [];
    const album = (k: string) => props.albums.find((a) => a.key === k);
    const lists = deviceLists(device, props.playlists);
    const sub = [removeN > 0 && t.removeN(count(removeN)), status.to_encode > 0 && t.convertN(count(status.to_encode)), next > 0 && bytesText(next)].filter(Boolean) as string[];
    return (
      <div ref={dropRef} className={dvClass} style={{ gap: 20 }}>
        <DeviceHead device={device} state={t.syncPreview} disabled={props.busy} onEdit={props.onEdit} />
        <div className="sum">
          <span><span className="n-hero tnum">+{count(status.next_tracks)}</span><span className="t-sub">{t.songsUnit}</span></span>
          {sub.length > 0 && <span className="t-sub tnum">{t.previewSub(sub)}</span>}
        </div>
        {total > 0 && (
          <div className="cap">
            <span className="l">
              <span>
                <RollNum className="n-hero" style={{ "--em": freeN.length * 0.6 } as React.CSSProperties}>{freeN}</RollNum>
                <span className="t-sub"> {t.free(freeU)}</span>
              </span>
              <span className="t-sub">
                {t.afterSyncL}{" "}
                {overflow > 0 ? <span className="tnum err">−{bytesText(overflow)}</span> : <span className="tnum hi">{bytesText(freeAfter)}</span>}
              </span>
            </span>
            <div className="c-bar" role="img" aria-label={t.barLabel(bytesText(other), bytesText(mto), bytesText(next), bytesText(Math.max(0, freeAfter)), bytesText(total))} style={barVars(total, other, mto, next)} />
          </div>
        )}
        <div className="dvb">
          {adding.length > 0 && (
            <>
              <p className="stl tnum">{t.addingAlbums(count(adding.length))}</p>
              <div className="syl">
                {adding.map((x) => {
                  const a = album(x.album_key);
                  const c = props.covers[x.album_key];
                  return (
                    <div key={x.album_key}>
                      <i style={c ? { backgroundImage: `url(${c})` } : undefined} />
                      <span style={{ minWidth: 0 }}>
                        <span className="t">{a?.title ?? x.album_key}</span>
                        <span className="a tnum">{[a?.artist, t.songsN(count(x.songs))].filter(Boolean).join(" · ")}</span>
                      </span>
                      <span className="s">{x.convert && t.convertTo(x.convert)}</span>
                    </div>
                  );
                })}
              </div>
            </>
          )}
          {lists.length > 0 && (
            <>
              <p className="stl tnum" style={adding.length > 0 ? { marginTop: 16 } : undefined}>{t.syncPlaylists(count(lists.length))}</p>
              <PlaylistRows lists={lists} covers={props.covers} />
            </>
          )}
          {removing.length > 0 && (
            <>
              <p className="stl tnum" style={adding.length > 0 || lists.length > 0 ? { marginTop: 16 } : undefined}>{t.removingSongs(count(removeN))}</p>
              <div className="syl">
                {removing.map((x, i) => {
                  const c = props.covers[x.album_key];
                  return (
                    <div key={i}>
                      <i style={c ? { backgroundImage: `url(${c})` } : undefined} />
                      <span style={{ minWidth: 0 }}>
                        <span className="t">{x.title}</span>
                        <span className="a">{x.artist}</span>
                      </span>
                      <span className="s" />
                    </div>
                  );
                })}
              </div>
            </>
          )}
        </div>
        <div className="dfoot">
          <Button kind="text" onClick={props.onCancelPreview}>{t.cancel}</Button>
          <Button kind="primary" large icon="sync" className="w1" disabled={!canSync} onClick={() => props.onSync()}>{t.sync}</Button>
        </div>
      </div>
    );
  }

  return (
    <div ref={dropRef} className={dvClass}>
      <DeviceHead device={device} state={props.state} disabled={props.busy} onEdit={props.onEdit} />
      {props.result}

      {device.connected && total > 0 && !props.result && (
        <div className="cap">
          <span className="l">
            <span>
              <RollNum className="n-hero" style={{ "--em": freeN.length * 0.6 } as React.CSSProperties}>{freeN}</RollNum>
              <span className="t-sub"> {t.free(freeU)}</span>
            </span>
            {next > 0 && (
              <span className="t-sub">
                {t.afterSyncL}{" "}
                {overflow > 0 ? <span className="tnum err">−{bytesText(overflow)}</span> : <span className="tnum hi">{bytesText(freeAfter)}</span>}
              </span>
            )}
          </span>
          <div
            className="c-bar"
            role="img"
            aria-label={t.barLabel(bytesText(other), bytesText(mto), bytesText(next), bytesText(Math.max(0, freeAfter)), bytesText(total))}
            style={barVars(total, other, mto, next)}
          />
        </div>
      )}

      {overflow > 0 ? <Message error>{t.notEnoughSpace}</Message> : limitOver > 0 && <Message error>{t.overLimit(bytesText(limitOver))}</Message>}
      {noFfmpeg && !props.result && (
        <div className="ebox" role="alert">
          <span className="hd"><Icon name="error" className="err" />{t.noFfmpeg}</span>
          <span className="t-sub tnum">{t.noFfmpegSub(status.to_encode)}</span>
          <div className="bt">
            <Button kind="primary" large onClick={props.onLocateFfmpeg}>{t.locateFfmpeg}</Button>
            {status.next_tracks > status.to_encode && <Button kind="text" disabled={props.busy} onClick={() => props.onSync(true)}>{t.syncWithoutConvert}</Button>}
          </div>
          <Button kind="text" className="dim2 bare" onClick={() => void api.openDoc("ffmpeg")}>{t.getFfmpeg}</Button>
        </div>
      )}
      {props.statusError && <Message error>{props.statusError}</Message>}

      <DeviceRows {...props} over={over} onSeeAllOf={setContents} only={target ? only : []} onlyError={target ? onlyError : null} onImport={setImporting} />
      {importDialog}

      <div className="dfoot">
        <span className="t-sub tnum">
          {device.connected && status && status.next_tracks > 0 && t.footAdd(count(status.next_tracks), bytesText(next))}
          {device.connected && status && removeN > 0 && `${status.next_tracks > 0 ? " · " : ""}${t.footRemove(count(removeN))}`}
          {device.connected && status && status.next_tracks === 0 && removeN === 0 && listsN > 0 && t.footPlaylists}
        </span>
        {overflow > 0 || limitOver > 0 ? (
          <Button kind="primary" large className="w1" onClick={props.onEdit}>{t.changeSyncItems}</Button>
        ) : (
          <Button kind="primary" large icon="sync" className="w1" disabled={!canSync} onClick={() => props.onSync()}>{t.sync}</Button>
        )}
      </div>
    </div>
  );
}

/** 自動更新プレイリストとアルバムの列。アルバムはドラッグして入れられる。 */
/** 機器に入れるもの（自動更新プレイリスト・アルバム・1曲ずつ入れた曲）。 */
function deviceItems(p: DevicePanelProps) {
  const s = p.device.settings!;
  const autos = (s.playlists ?? []).map((id) => p.playlists?.find((x) => x.id === id)).filter((x): x is PlaylistSummary => !!x);
  const albums = s.scope.kind === "all" ? p.albums : s.scope.albums.map((k) => p.albums.find((a) => a.key === k)).filter((a): a is AlbumView => !!a);
  const songs = (s.songs ?? []).map((id) => p.songs?.find((x) => x.id === id)).filter((x): x is SongRow => !!x);
  return { autos, albums, songs };
}

function SongLine({ s, cover, onRemove, onMenu }: { s: SongRow; cover: string | null | undefined; onRemove?: () => void; onMenu: (e: React.MouseEvent, id: string) => void }) {
  return (
    <div
      className="dsong"
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(e, s.id);
      }}
    >
      <i style={cover ? { backgroundImage: `url(${cover})` } : undefined} />
      <span className="t" title={s.title}>{s.title}</span>
      <span className="a" title={s.artist}>{s.artist}</span>
      {onRemove && (
        <button type="button" className="c-btn icon dim2 xs" aria-label={t.removeFromSync} title={t.removeFromSync} onClick={onRemove}>
          <Icon name="close" size={18} />
        </button>
      )}
    </div>
  );
}

function DeviceContents(p: DevicePanelProps & { tab: ContentsTab; onTab: (t: ContentsTab) => void; onBack: () => void; dropRef: (n: HTMLDivElement | null) => void; dvClass: string }) {
  const s = p.device.settings!;
  const { autos, albums, songs } = deviceItems(p);
  const title = p.tab === "albums" ? t.albumsHead : p.tab === "songs" ? t.songsHead : t.autoAlbums;
  // アルバムを外せるのは「選んだアルバム」のときだけ（「全部」なら外すと選んだアルバムに変わる）。
  const x = (label: string, onClick: () => void) => (
    <button type="button" className="xb" aria-label={label} title={label} onClick={onClick}>
      <Icon name="close" size={18} />
    </button>
  );
  return (
    <div ref={p.dropRef} className={p.dvClass} style={{ gap: 20 }}>
      <div className="dvh">
        <button type="button" className="c-btn icon dim2" aria-label={t.back} title={t.back} onClick={p.onBack}><Icon name="arrow_back" /></button>
        <div style={{ flex: 1, minWidth: 0 }}>
          <span className="t-cap">{s.name}</span>
          <div className="nm" style={{ marginTop: 4 }}>{title}</div>
        </div>
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
        <Seg<ContentsTab> value={p.tab} label={title} onChange={p.onTab} options={[["albums", t.albumsHead], ["songs", t.songsHead], ["autos", t.autoAlbums]]} />
        {p.status && <span className="t-sub tnum" style={{ marginLeft: "auto" }}>{t.contentsValue(count(albums.length), count(p.status.mto_tracks), bytesText(p.status.mto_bytes))}</span>}
      </div>
      <div className="dvb scroll">
        {p.tab === "albums" && (
          <div className="dg4">
            {albums.map((a) => {
              const c = p.covers[a.key];
              return (
                <div key={a.key} className="alb" onClick={cardClick(() => p.onOpenAlbum(a.key))} onContextMenu={(e) => { e.preventDefault(); p.onAlbumMenu(e, a.key); }}>
                  <div className="cvw">
                    <button type="button" className="cv" aria-label={a.title} style={c ? { backgroundImage: `url(${c})` } : undefined} onClick={() => p.onOpenAlbum(a.key)}>
                      {!c && <span className="cv-t">{a.title}</span>}
                    </button>
                    {x(t.removeFromSync, () => p.onRemoveAlbum(a.key))}
                  </div>
                  <span className="a1" title={a.title}>{a.title}</span>
                  <span className="a2">{a.artist}</span>
                </div>
              );
            })}
          </div>
        )}
        {p.tab === "songs" && (
          <div className="dsongs">
            {songs.map((x2) => <SongLine key={x2.id} s={x2} cover={p.covers[x2.album_key]} onRemove={() => p.onRemoveSong(x2.id)} onMenu={p.onSongMenu} />)}
          </div>
        )}
        {p.tab === "autos" && (
          <div className="dg4">
            {autos.map((a) => (
              <div key={a.id} className="alb" onClick={cardClick(() => p.onOpenAuto(a))}>
                <div className="cvw">
                  <button type="button" className="mx4" aria-label={a.name} onClick={() => p.onOpenAuto(a)}>
                    {[0, 1, 2, 3].map((i) => {
                      const c = p.covers[a.album_keys[i] ?? ""];
                      return <i key={i} style={c ? { backgroundImage: `url(${c})` } : undefined} />;
                    })}
                  </button>
                  {x(t.removeFromSync, () => p.onRemoveAuto(a.id))}
                </div>
                <span className="a1" title={a.name}>{a.name}</span>
                <span className="a2 tnum">{t.songsN(count(a.tracks))}</span>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

/** カードの名前や補足を押しても開く（キーボードでは中のジャケットのボタンで開く）。中の「外す」ボタンは除く。 */
function cardClick(open: () => void) {
  return (e: React.MouseEvent) => {
    if ((e.target as Element).closest("button")) return;
    open();
  };
}

function DeviceRows(p: DevicePanelProps & { over: boolean; onSeeAllOf: (t: ContentsTab) => void; only: DeviceOnlyAlbum[] | null; onlyError: string | null; onImport: (keys: string[]) => void }) {
  const s = p.device.settings!;
  const { autos, albums, songs } = deviceItems(p);
  const canDrop = s.scope.kind === "albums";

  return (
    <div className={p.over ? "dvb over" : "dvb"}>
      <div className="dvr">
        <div className="lh">
          <h3>{t.autoAlbums}</h3>
          {autos.length > 0 && <span className="t-sub tnum">{t.autoAlbumsN(count(autos.length))}</span>}
          <button type="button" className="c-btn text" onClick={p.onAddAuto}>{t.addAuto}</button>
        </div>
        {autos.length > 0 && (
          <div className="dstrip dgrid">
            {autos.map((a) => (
              <div
                key={a.id}
                className="alb"
                onClick={cardClick(() => p.onOpenAuto(a))}
                onContextMenu={(e) => {
                  e.preventDefault();
                  p.onAutoMenu(e, a);
                }}
              >
                <button type="button" className="mx4" aria-label={a.name} onClick={() => p.onOpenAuto(a)}>
                  {[0, 1, 2, 3].map((i) => {
                    const c = p.covers[a.album_keys[i] ?? ""];
                    return <i key={i} style={c ? { backgroundImage: `url(${c})` } : undefined} />;
                  })}
                </button>
                <span className="a1" title={a.name}>{a.name}</span>
                <span className="a2 tnum">{t.songsN(count(a.tracks))}{a.refresh ? ` · ${t.refreshShort[a.refresh]}` : ""}</span>
              </div>
            ))}
          </div>
        )}
      </div>

      <div className="dvr">
        <div className="lh">
          <h3>{t.albumsHead}</h3>
          <span className="t-sub tnum">{t.albumsN2(count(albums.length))}</span>
          {albums.length > 0 && <button type="button" className="c-btn text" onClick={() => p.onSeeAllOf("albums")}>{t.seeAll}</button>}
        </div>
        <Strip className="dstrip">
          {canDrop && (
            <div className="alb slot">
              <div className="drop" title={t.dropAlbum} aria-label={t.dropAlbum} role="img">
                <Icon name="add" />
              </div>
            </div>
          )}
          {albums.slice(0, 24).map((a) => {
            const c = p.covers[a.key];
            return (
              <div
                key={a.key}
                className="alb"
                onClick={cardClick(() => p.onOpenAlbum(a.key))}
                onContextMenu={(e) => {
                  e.preventDefault();
                  p.onAlbumMenu(e, a.key);
                }}
              >
                <button type="button" className="cv" aria-label={a.title} style={c ? { backgroundImage: `url(${c})` } : undefined} onClick={() => p.onOpenAlbum(a.key)}>
                  {!c && <span className="cv-t">{a.title}</span>}
                </button>
                <span className="a1" title={a.title}>{a.title}</span>
                <span className="a2">{a.artist}</span>
              </div>
            );
          })}
        </Strip>
      </div>

      {songs.length > 0 && (
        <div className="dvr">
          <div className="lh">
            <h3>{t.songsHead}</h3>
            <span className="t-sub tnum">{t.songsN(count(songs.length))}</span>
            <button type="button" className="c-btn text" onClick={() => p.onSeeAllOf("songs")}>{t.seeAll}</button>
          </div>
          <div className="dsongs">
            {songs.slice(0, 5).map((x) => <SongLine key={x.id} s={x} cover={p.covers[x.album_key]} onMenu={p.onSongMenu} />)}
          </div>
        </div>
      )}

      {(p.only === null || p.only.length > 0 || p.onlyError) && (
        <div className="dvr">
          <div className="lh">
            <h3>{t.notOnPc}</h3>
            <span className="t-sub tnum">{p.onlyError ?? (p.only === null ? t.searchingDevice : t.albumsN2(count(p.only.length)))}</span>
            {p.only && !p.onlyError && <button type="button" className="c-btn text" onClick={() => p.onImport([])}>{t.importAll}</button>}
          </div>
          {p.only && (
            <Strip className="dstrip">
              {p.only.map((a) => (
                <div
                  key={a.key}
                  className="alb only"
                  onClick={() => p.onImport([a.key])}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    p.onOnlyMenu(e, () => p.onImport([a.key]));
                  }}
                >
                  <button type="button" className="cv" aria-label={a.title} style={a.cover ? { backgroundImage: `url(${a.cover})` } : undefined}>
                    {!a.cover && <span className="cv-t">{a.title}</span>}
                    {a.converted && <span className="cvtag">{t.converted}</span>}
                  </button>
                  <span className="a1" title={a.title}>{a.title}</span>
                  <span className="a2">{a.artist}</span>
                </div>
              ))}
            </Strip>
          )}
        </div>
      )}
    </div>
  );
}
