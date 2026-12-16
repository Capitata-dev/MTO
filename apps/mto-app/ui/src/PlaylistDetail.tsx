// 自分で作ったプレイリストの中身。並びはアルバムの詳細と同じ：左にジャケット（2×2）と情報、右に曲の一覧。
// 再生は行のダブルクリック（Enter）か右クリックメニュー。Delete で行をプレイリストから外す。
// 名前は押すとその場で直せる（Enter か外を押すと決まり、Esc でやめる）。削除の確認もここに置く。
import { useEffect, useMemo, useRef, useState } from "react";
import { api, type AlbumView, type PlaylistSummary, type SongRow } from "./api";
import { count, duration, lengthText } from "./format";
import { Button, ConfirmPop, Dialog, Field, Icon, IconButton, Message, ttlClass } from "./ui";
import { t } from "./text";
import { startDrag } from "./drag";
import { flyToBar } from "./motion";
import { ArtistLinks } from "./ArtistLinks";

export function PlaylistDetail(props: {
  playlist: PlaylistSummary;
  songs: SongRow[] | undefined;
  covers: Record<string, string | null>;
  playingId: string | null;
  onBack: () => void;
  onEdit: () => void;
  /** 名前を直している（作った直後もこの状態で開く）。 */
  renaming: boolean;
  onRenameStart: () => void;
  /** 決まった名前。null はやめたとき。 */
  onRenameDone: (name: string | null) => void;
  onDelete: () => void;
  onPlay: (index: number) => void;
  onRemove: (index: number) => void;
  onMenu: (e: React.MouseEvent, index: number) => void;
  onProps: (index: number) => void;
  onOpenArtist?: (name: string) => void;
}) {
  const p = props.playlist;
  const songs = props.songs;
  const cells = [0, 1, 2, 3].map((i) => {
    const key = p.album_keys[i];
    const url = key ? props.covers[key] : null;
    return <i key={i} style={url ? { backgroundImage: `url(${url})` } : undefined} />;
  });

  const has = (songs?.length ?? 0) > 0;
  const minutes = (songs ?? []).reduce((n, x) => n + x.duration_ms, 0);

  // アルバム・まとめと同じ並び：左に大きなジャケット（2×2）と名前と操作、右に曲の一覧（画面をそろえる）。
  return (
    <div className="paged">
      <div className="backbar"><IconButton icon="arrow_back" label={t.back} onClick={props.onBack} /></div>
      <div className="pg alp">
        <section className="hero" aria-label={t.playlistInfo}>
          <div className="big mx4" data-cover aria-hidden="true">{cells}</div>
          <div className="meta">
            <span className="t-cap">{t.mixCap}</span>
            {props.renaming ? (
              <NameEdit initial={p.name} onDone={props.onRenameDone} />
            ) : (
              <h1 className={ttlClass(p.name)}>
                <button type="button" className="name-btn" title={t.renameTitle} onClick={props.onRenameStart}>{p.name}</button>
              </h1>
            )}
            <span className="t-sub sub1 tnum">{t.songsLength(count(p.tracks), lengthText(minutes || p.duration_ms))}</span>
            <div className="row2">
              <button type="button" className="c-btn primary large" disabled={!has} onClick={() => {
                flyToBar(document.querySelector<HTMLElement>("[data-cover]"));
                props.onPlay(0);
              }}>
                <Icon name="play_arrow" />
                {t.play}
              </button>
              <Button kind="text" onClick={props.onEdit}>{t.editSongs}</Button>
              <Button kind="text" onClick={props.onDelete}>{t.deletePlaylist}</Button>
            </div>
          </div>
        </section>

        {/* 曲がないときは、空の箱を出さない（曲は「曲を編集…」で入れる）。 */}
        {has && <section className="tc" aria-label={t.songsTable}>
          {songs?.map((s, i) => {
            const now = s.id === props.playingId;
            return (
              <div
                key={`${i}-${s.id}`}
                className={now ? "tr pl on" : "tr pl"}
                tabIndex={0}
                onPointerDown={(e) => startDrag(e, { kind: "song", id: s.id, label: s.title })}
                aria-current={now ? "true" : undefined}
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
                {now ? (
                  <span className="n eq" role="img" aria-label={t.nowPlaying}><Icon name="graphic_eq" size={16} /></span>
                ) : (
                  <span className="n tnum">{i + 1}</span>
                )}
                <span className="ellipsis" title={s.title}>{s.title}</span>
                <ArtistLinks className="s" name={s.artist} onOpen={props.onOpenArtist} />
                <span className="d tnum">{duration(s.duration_ms / 1000)}</span>
                <IconButton icon="more_horiz" label={t.moreActions} className="rm" onClick={(e) => props.onMenu(e, i)} />
              </div>
            );
          })}
        </section>}
      </div>
    </div>
  );
}

/** 名前をその場で直す欄。開いたときは全部を選んでおく。 */
function NameEdit(props: { initial: string; onDone: (name: string | null) => void }) {
  const [name, setName] = useState(props.initial);
  const ref = useRef<HTMLInputElement>(null);
  const done = useRef(false);
  useEffect(() => {
    ref.current?.focus();
    ref.current?.select();
  }, []);
  const finish = (v: string | null) => {
    if (done.current) return;
    done.current = true;
    props.onDone(v === null || !v.trim() || v.trim() === props.initial ? null : v.trim());
  };
  return (
    <label className="c-field name-edit">
      <input
        ref={ref}
        value={name}
        aria-label={t.name}
        onChange={(e) => setName(e.target.value)}
        onBlur={() => finish(name)}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return;
          if (e.key === "Enter") finish(name);
          if (e.key === "Escape") {
            e.stopPropagation();
            finish(null);
          }
        }}
      />
    </label>
  );
}

/** プレイリストの削除の確認。PC の曲は消さない。 */
export function DeletePlaylistPop(props: { name: string; busy: boolean; onDelete: () => void; onClose: () => void }) {
  return <ConfirmPop warn icon="delete" title={t.deleteConfirm(props.name)} sub={t.deleteConfirmSub} action={t.deleteBtn} busy={props.busy} onConfirm={props.onDelete} onClose={props.onClose} />;
}

/** 「{name}」を編集（mode "edit"）と「{name}」に追加（mode "add"、作った直後に開く）。
 *  左でアルバムを選び、右で曲にチェックを付ける。チェックは「このプレイリストに入っている」。
 *  編集：付けた曲は最後に足し、外した曲は外す。追加：もう入っている曲はチェックが付いたまま押せず、付けた曲を最後に足す。
 *  検索に入れると、右は合う曲をアルバムをまたいで並べる。左のアルバムを押すと、右はそのアルバムの曲に戻る。 */
export function PlaylistEditDialog(props: {
  mode: "edit" | "add";
  playlist: PlaylistSummary;
  songs: SongRow[];
  albums: AlbumView[];
  covers: Record<string, string | null>;
  onClose: () => void;
  onSaved: () => void;
}) {
  const add = props.mode === "add";
  const [all, setAll] = useState<SongRow[] | null>(null);
  // 編集はプレイリストの今の並び、追加はこれから足す曲だけ。
  const [sel, setSel] = useState<string[]>(() => (add ? [] : props.songs.map((s) => s.id)));
  const [query, setQuery] = useState("");
  const [current, setCurrent] = useState<string | null>(null);
  const [albumPicked, setAlbumPicked] = useState(false);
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

  const had = useMemo(() => new Set(add ? props.songs.map((s) => s.id) : []), [add, props.songs]);
  const selSet = useMemo(() => new Set(sel), [sel]);
  const isOn = (id: string) => selSet.has(id) || had.has(id);
  const q = query.trim().toLowerCase();
  const albums = useMemo(() => {
    if (!q) return props.albums;
    return props.albums.filter(
      (a) => `${a.title} ${a.artist}`.toLowerCase().includes(q) || (byAlbum.get(a.key) ?? []).some((s) => s.title.toLowerCase().includes(q)),
    );
  }, [props.albums, q, byAlbum]);
  const found = useMemo(() => (q && all ? all.filter((s) => s.title.toLowerCase().includes(q)) : []), [q, all]);
  const searching = !!q && !albumPicked;

  // 最初は、プレイリストに曲が入っているアルバムのうち一番上を開く。
  useEffect(() => {
    if (current || !all) return;
    const first = props.albums.find((a) => (byAlbum.get(a.key) ?? []).some((s) => had.has(s.id) || selSet.has(s.id))) ?? props.albums[0];
    if (first) setCurrent(first.key);
  }, [all]); // eslint-disable-line react-hooks/exhaustive-deps

  const album = props.albums.find((a) => a.key === current) ?? null;
  const tracks = (current && byAlbum.get(current)) || [];
  const open = tracks.filter((s) => !had.has(s.id));
  const have = tracks.filter((s) => isOn(s.id)).length;
  const toggle = (ids: string[], on: boolean) => {
    const free = ids.filter((id) => !had.has(id));
    setSel((cur) => (on ? [...cur, ...free.filter((id) => !cur.includes(id))] : cur.filter((id) => !free.includes(id))));
  };
  const total = sel.reduce((n, id) => n + (length.get(id) ?? 0), 0);

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      if (add) await api.playlistAdd(props.playlist.id, sel);
      else await api.playlistSetTracks(props.playlist.id, sel);
      props.onSaved();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };

  const checkRow = (s: SongRow, body: React.ReactNode, cls: string) => {
    const on = isOn(s.id);
    return (
      <button key={s.id} type="button" role="checkbox" className={had.has(s.id) ? `${cls} c-check in` : `${cls} c-check`} aria-checked={on} disabled={had.has(s.id)} onClick={() => toggle([s.id], !on)}>
        <span className="box">{on && <Icon name="check" size={14} />}</span>
        {body}
      </button>
    );
  };

  return (
    <Dialog
      title={add ? t.addToPlaylistTitle(props.playlist.name) : t.editPlaylistTitle(props.playlist.name)}
      sub={add ? undefined : t.songsLength(count(sel.length), lengthText(total))}
      width={1000}
      busy={busy}
      onClose={props.onClose}
      foot={
        <div className="ap-foot">
          <div />
          <div className="ap-btns">
            <Button large onClick={props.onClose}>{t.cancel}</Button>
            <Button kind="primary" large disabled={busy || !all || (add && sel.length === 0)} onClick={save}>
              {add ? t.addSongsN(count(sel.length)) : t.save}
            </Button>
          </div>
        </div>
      }
    >
      <div className="pk-body">
        <div className="pk-left">
          <Field
            icon="search"
            type="search"
            value={query}
            placeholder={t.search}
            label={t.searchAlbums}
            onChange={(v) => {
              setQuery(v);
              setAlbumPicked(false);
            }}
          />
          <div className="pk-albums" role="listbox" aria-label={t.albums}>
            {albums.map((a) => {
              const n = (byAlbum.get(a.key) ?? []).filter((s) => (add ? selSet.has(s.id) : isOn(s.id))).length;
              const url = props.covers[a.key];
              const cur = !searching && a.key === current;
              return (
                <button
                  key={a.key}
                  type="button"
                  className="pk-al"
                  role="option"
                  aria-selected={cur}
                  aria-current={cur ? "true" : undefined}
                  onClick={() => {
                    setCurrent(a.key);
                    setAlbumPicked(true);
                  }}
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
          {searching ? (
            <>
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <span className="t-head">{t.songsMatching(query.trim())}</span>
                {all && <span className="t-sub tnum">{t.songsN(count(found.length))}</span>}
              </div>
              {all && found.length === 0 && <span className="t-sub">{t.noMatchingSongs}</span>}
              <div className="pk-tracks">
                {found.map((s) =>
                  checkRow(
                    s,
                    <>
                      <span style={{ minWidth: 0 }}>
                        <span className="tt" title={s.title}>{s.title}</span>
                        <span className="ar" title={`${s.artist} · ${s.album}`}>{s.artist} · {s.album}</span>
                      </span>
                      <span className="tnum r dim">{duration(s.duration_ms / 1000)}</span>
                    </>,
                    "pk-sr",
                  ),
                )}
              </div>
            </>
          ) : (
            <>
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
                    disabled={open.length === 0}
                    onClick={() => toggle(open.map((s) => s.id), have < tracks.length)}
                  >
                    <span className="box">
                      {have === tracks.length && <Icon name="check" size={14} />}
                      {have > 0 && have < tracks.length && <Icon name="remove" size={14} />}
                    </span>
                    <span className="t-sub" style={{ gridColumn: "2 / 5" }}>{t.selectAll}</span>
                  </button>
                  {tracks.map((s) =>
                    checkRow(
                      s,
                      <>
                        <span className="tnum r mute">{s.no ?? ""}</span>
                        <span className="ellipsis" title={s.title}>{s.title}</span>
                        <span className="tnum r dim">{duration(s.duration_ms / 1000)}</span>
                      </>,
                      "pk-tr",
                    ),
                  )}
                </div>
              )}
            </>
          )}
        </div>
      </div>
      {error && <Message error>{error}</Message>}
    </Dialog>
  );
}
