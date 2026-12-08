// 自分で作ったプレイリストの中身。並びはアルバムの詳細と同じ：上にジャケット（2×2）と情報、下に曲の表。
// 再生は行のダブルクリック（Enter）か右クリックメニュー。Delete で行をプレイリストから外す。
// あわせて、作る・名前を変更のダイアログと、削除の確認もここに置く。
import { useState } from "react";
import type { PlaylistSummary, SongRow } from "./api";
import { count, duration, lengthText } from "./format";
import { Button, Dialog, Field, Icon, IconButton, Message } from "./ui";
import { t } from "./text";

export function PlaylistDetail(props: {
  playlist: PlaylistSummary;
  songs: SongRow[] | undefined;
  covers: Record<string, string | null>;
  playingId: string | null;
  onBack: () => void;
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
