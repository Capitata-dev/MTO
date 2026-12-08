// 自分で作ったプレイリストの中身。並びはアルバムの詳細と同じ：上にジャケット（2×2）と情報、下に曲の表。
// 再生は行のダブルクリック（Enter）か右クリックメニュー。Delete で行をプレイリストから外す。
// あわせて、作る・名前を変更のダイアログと、削除の確認もここに置く。
import { useEffect, useMemo, useState } from "react";
import { api, type AlbumView, type PlaylistSummary, type SongRow } from "./api";
import { count, duration, lengthText } from "./format";
import { Button, Dialog, Field, Icon, IconButton, Message } from "./ui";
import { t } from "./text";

export function PlaylistDetail(props: {
  playlist: PlaylistSummary;
  songs: SongRow[] | undefined;
  covers: Record<string, string | null>;
  playingId: string | null;
  onBack: () => void;
  onEdit: () => void;
  onRename: () => void;
  onDelete: () => void;
  onPlay: (index: number) => void;
  onRemove: (index: number) => void;
  onMenu: (e: React.MouseEvent, index: number) => void;
  onProps: (index: number) => void;
}) {
  const p = props.playlist;
  const songs = props.songs;
  const cells = [0, 1, 2, 3].map((i) => {
    const key = p.album_keys[i];
    const url = key ? props.covers[key] : null;
    return <i key={i} style={url ? { backgroundImage: `url(${url})` } : undefined} />;
  });

  return (
    <main className="main">
      <div className="h8" style={{ height: 32 }}>
        <Button kind="text" icon="arrow_back" className="back" onClick={props.onBack}>{t.playlists}</Button>
      </div>

      <section className="detail-head" aria-label={t.playlistInfo}>
        <span className="mix-cover" aria-hidden="true" style={{ width: 240 }}>{cells}</span>
        <div className="v16" style={{ gap: 20, minWidth: 0 }}>
          <div className="v16" style={{ gap: 4 }}>
            <h1 className="t-title">{p.name}</h1>
            <span className="t-sub mute tnum">{t.songsLength(count(p.tracks), lengthText(p.duration_ms))}</span>
          </div>
          <div className="h8">
            <Button kind="primary" className="w1" onClick={props.onEdit}>{t.editSongs}</Button>
            <Button className="w1" onClick={props.onRename}>{t.rename}</Button>
            <Button kind="text" onClick={props.onDelete}>{t.deletePlaylist}</Button>
          </div>
        </div>
      </section>

      <section aria-label={t.songsTable} style={{ minWidth: 0, display: "flex", flexDirection: "column" }}>
        <div className="trow pl hd">
          <span className="r">{t.colNo}</span>
          <span>{t.colTitle}</span>
          <span>{t.colArtist}</span>
          <span>{t.colAlbum}</span>
          <span className="r">{t.colTime}</span>
        </div>
        {songs && songs.length === 0 && <span className="t-sub" style={{ padding: "12px 8px" }}>{t.playlistEmpty}</span>}
        {songs?.map((s, i) => (
          <div
            key={`${i}-${s.id}`}
            className="trow pl"
            tabIndex={0}
            aria-current={s.id === props.playingId ? "true" : undefined}
            onDoubleClick={() => props.onPlay(i)}
            onContextMenu={(e) => {
              e.preventDefault();
              props.onMenu(e, i);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && e.altKey) {
                e.preventDefault();
                props.onProps(i);
              } else if (e.key === "Enter") {
                e.preventDefault();
                props.onPlay(i);
              } else if (e.key === "Delete") {
                e.preventDefault();
                props.onRemove(i);
              }
            }}
          >
            <span className="tnum r mute">{i + 1}</span>
            <span className="ellipsis" title={s.title}>{s.title}</span>
            <span className="ellipsis dim" title={s.artist}>{s.artist}</span>
            <span className="ellipsis dim" title={s.album}>{s.album}</span>
            <span className="tnum r dim">{duration(s.duration_ms / 1000)}</span>
          </div>
        ))}
      </section>
    </main>
  );
}

/** プレイリストを作る・名前を変更。項目は名前だけなので、項目名は横に出さず欄の中に「名前」と出す。 */
export function PlaylistNameDialog(props: { rename?: PlaylistSummary; onClose: () => void; onSave: (name: string) => Promise<void> }) {
  const [name, setName] = useState(props.rename?.name ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const can = !busy && !!name.trim();
  const save = async () => {
    if (!can) return;
    setBusy(true);
    setError(null);
    try {
      await props.onSave(name.trim());
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };
  return (
    <Dialog
      title={props.rename ? t.renameTitle : t.newPlaylistTitle}
      width={488}
      busy={busy}
      onClose={props.onClose}
      foot={
        <div className="pn-acts">
          <Button large onClick={props.onClose}>{t.cancel}</Button>
          <Button kind="primary" large disabled={!can} onClick={save}>{props.rename ? t.save : t.create}</Button>
        </div>
      }
    >
      <Field width="w3" value={name} placeholder={t.name} autoFocus onEnter={save} onChange={setName} />
      {error && <Message error>{error}</Message>}
    </Dialog>
  );
}

/** プレイリストの削除の確認。PC の曲は消さない。 */
export function DeletePlaylistPop(props: { name: string; busy: boolean; onDelete: () => void; onClose: () => void }) {
  return (
    <div className="c-backdrop" style={{ zIndex: 30 }} onMouseDown={(ev) => ev.target === ev.currentTarget && !props.busy && props.onClose()}>
      <section className="c-pop" role="alertdialog" aria-labelledby="del-title">
        <div className="hd">
          <Icon name="delete" size={24} />
          <span id="del-title" className="t-head">{t.deleteConfirm(props.name)}</span>
        </div>
        <span className="sub t-sub">{t.deleteConfirmSub}</span>
        <div className="acts">
          <Button kind="primary" disabled={props.busy} onClick={props.onDelete}>{t.deleteBtn}</Button>
        </div>
        <span className="x"><IconButton icon="close" label={t.close} onClick={props.onClose} /></span>
      </section>
    </div>
  );
}

/** 「{name}」を編集。左でアルバムを選び、右で曲にチェックを付ける。チェックは「このプレイリストに入っている」。
 *  付けた曲は最後に足し、外した曲は外す。保存を押すまで反映しない。 */
export function PlaylistEditDialog(props: {
  playlist: PlaylistSummary;
  songs: SongRow[];
  albums: AlbumView[];
  covers: Record<string, string | null>;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [all, setAll] = useState<SongRow[] | null>(null);
  const [sel, setSel] = useState<string[]>(() => props.songs.map((s) => s.id));
  const [query, setQuery] = useState("");
  const [current, setCurrent] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.librarySongs().then((p) => setAll(p.songs), (e) => setError(String(e)));
  }, []);

  // アルバムごとの曲（ディスクと曲番号の順）と、曲の長さ。
  const { byAlbum, length } = useMemo(() => {
    const byAlbum = new Map<string, SongRow[]>();
    const length = new Map<string, number>();
    for (const s of [...props.songs, ...(all ?? [])]) length.set(s.id, s.duration_ms);
    for (const s of all ?? []) {
      const list = byAlbum.get(s.album_key);
      if (list) list.push(s);
      else byAlbum.set(s.album_key, [s]);
    }
    for (const list of byAlbum.values()) list.sort((a, b) => (a.disc ?? 0) - (b.disc ?? 0) || (a.no ?? 0) - (b.no ?? 0));
    return { byAlbum, length };
  }, [all, props.songs]);

  const selSet = useMemo(() => new Set(sel), [sel]);
  const albums = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return props.albums;
    return props.albums.filter(
      (a) => `${a.title} ${a.artist}`.toLowerCase().includes(q) || (byAlbum.get(a.key) ?? []).some((s) => s.title.toLowerCase().includes(q)),
    );
  }, [props.albums, query, byAlbum]);

  // 最初は、プレイリストに曲が入っているアルバムのうち一番上を開く。
  useEffect(() => {
    if (current || !all) return;
    const first = props.albums.find((a) => (byAlbum.get(a.key) ?? []).some((s) => selSet.has(s.id))) ?? props.albums[0];
    if (first) setCurrent(first.key);
  }, [all]); // eslint-disable-line react-hooks/exhaustive-deps

  const album = props.albums.find((a) => a.key === current) ?? null;
  const tracks = (current && byAlbum.get(current)) || [];
  const have = tracks.filter((s) => selSet.has(s.id)).length;
  const toggle = (ids: string[], on: boolean) =>
    setSel((cur) => (on ? [...cur, ...ids.filter((id) => !cur.includes(id))] : cur.filter((id) => !ids.includes(id))));
  const total = sel.reduce((n, id) => n + (length.get(id) ?? 0), 0);

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.playlistSetTracks(props.playlist.id, sel);
      props.onSaved();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };

  return (
    <Dialog
      title={t.editPlaylistTitle(props.playlist.name)}
      sub={t.songsLength(count(sel.length), lengthText(total))}
      width={1000}
      busy={busy}
      onClose={props.onClose}
      foot={
        <div className="ap-foot">
          <div />
          <div className="ap-btns">
            <Button large onClick={props.onClose}>{t.cancel}</Button>
            <Button kind="primary" large disabled={busy || !all} onClick={save}>{t.save}</Button>
          </div>
        </div>
      }
    >
      <div className="pk-body">
        <div className="pk-left">
          <Field icon="search" type="search" value={query} placeholder={t.search} label={t.searchAlbums} onChange={setQuery} />
          <div className="pk-albums" role="listbox" aria-label={t.albums}>
            {albums.map((a) => {
              const n = (byAlbum.get(a.key) ?? []).filter((s) => selSet.has(s.id)).length;
              const url = props.covers[a.key];
              return (
                <button
                  key={a.key}
                  type="button"
                  className="pk-al"
                  role="option"
                  aria-selected={a.key === current}
                  aria-current={a.key === current ? "true" : undefined}
                  onClick={() => setCurrent(a.key)}
                >
                  <i style={url ? { backgroundImage: `url(${url})` } : undefined} />
                  <span style={{ minWidth: 0 }}>
                    <span className="tt" title={a.title}>{a.title}</span>
                    <span className="ar" title={a.artist}>{a.artist}</span>
                  </span>
                  <span className="t-sub tnum">{n > 0 ? t.songsN(count(n)) : ""}</span>
                </button>
              );
            })}
          </div>
        </div>

        <div className="pk-right">
          {album && (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <span className="t-head">{album.title}</span>
              <span className="t-sub tnum">{[album.artist, album.year, t.songsN(count(album.tracks))].filter(Boolean).join(" · ")}</span>
            </div>
          )}
          {tracks.length > 0 && (
            <div className="pk-tracks">
              <button
                type="button"
                role="checkbox"
                className="pk-tr all c-check"
                aria-checked={have === 0 ? false : have === tracks.length ? true : "mixed"}
                onClick={() => toggle(tracks.map((s) => s.id), have < tracks.length)}
              >
                <span className="box">
                  {have === tracks.length && <Icon name="check" size={14} />}
                  {have > 0 && have < tracks.length && <Icon name="remove" size={14} />}
                </span>
                <span className="t-sub" style={{ gridColumn: "2 / 5" }}>{t.selectAll}</span>
              </button>
              {tracks.map((s) => {
                const on = selSet.has(s.id);
                return (
                  <button key={s.id} type="button" role="checkbox" className="pk-tr c-check" aria-checked={on} onClick={() => toggle([s.id], !on)}>
                    <span className="box">{on && <Icon name="check" size={14} />}</span>
                    <span className="tnum r mute">{s.no ?? ""}</span>
                    <span className="ellipsis" title={s.title}>{s.title}</span>
                    <span className="tnum r dim">{duration(s.duration_ms / 1000)}</span>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </div>
      {error && <Message error>{error}</Message>}
    </Dialog>
  );
}
