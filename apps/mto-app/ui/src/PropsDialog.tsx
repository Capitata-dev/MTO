// プロパティ。デザイン案の「プロパティ（一般・ファイル）」の板に合わせる。
// 1曲・アルバム全体のどちらでも開く。曲ごとに値が違う項目は「（複数の値）」と出し、触らなければそのまま残す。
import { useEffect, useState } from "react";
import { api, type AlbumCandidate, type PropsView } from "./api";
import { coverChanged } from "./Library";
import { Candidate } from "./NewSongsReview";
import { openDialog } from "./host";
import { bytesText, duration, when } from "./format";
import { Button, Dialog, Disclosure, Message, Seg } from "./ui";
import { t } from "./text";

type Tab = "general" | "cover" | "file";

const MAIN: [string, string][] = [
  ["title", t.fTitle],
  ["artist", t.fArtist],
  ["album", t.fAlbum],
  ["album_artist", t.fAlbumArtist],
  ["composer", t.fComposer],
  ["lyricist", t.fLyricist],
  ["genre", t.fGenre],
  ["date", t.fDate],
];
const MORE: [string, string][] = [
  ["artist_sort", t.fArtistSort],
  ["album_artist_sort", t.fAlbumArtistSort],
  ["isrc", t.fIsrc],
  ["label", t.fLabel],
  ["mb_release", t.fMbRelease],
  ["mb_recording", t.fMbRecording],
];

export function PropsDialog(props: { album: string | null; ids: string[]; title: string; onClose: () => void; onSaved: () => void }) {
  const [view, setView] = useState<PropsView | null>(null);
  const [edits, setEdits] = useState<Record<string, string>>({});
  const [tab, setTab] = useState<Tab>("general");
  const [cover, setCover] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.propsRead(props.album, props.ids).then(setView, (e) => setError(String(e)));
  }, [props.album, props.ids]);

  useEffect(() => {
    if (view?.album_key) api.albumCover(view.album_key).then(setCover, console.error);
  }, [view?.album_key]);

  // ジャケットの差し替え（アルバムのときだけ）。
  const [cands, setCands] = useState<AlbumCandidate[] | null>(null);
  const [coverBusy, setCoverBusy] = useState(false);
  const coverDone = async (key: string) => {
    setCover(await api.albumCover(key));
    coverChanged.dispatchEvent(new CustomEvent("change", { detail: key }));
  };
  const withCover = async (f: (key: string) => Promise<void>) => {
    const key = view?.album_key;
    if (!key) return;
    setCoverBusy(true);
    setError(null);
    try {
      await f(key);
    } catch (e) {
      setError(String(e));
    } finally {
      setCoverBusy(false);
    }
  };
  const findOnMb = () => withCover(async (key) => setCands(await api.albumCandidates(key, null)));
  const chooseImage = () =>
    withCover(async (key) => {
      const f = await openDialog({ multiple: false, directory: false, filters: [{ name: t.propsCover, extensions: ["jpg", "jpeg", "png", "webp", "bmp", "gif"] }] });
      if (typeof f !== "string") return;
      await api.setAlbumImage(key, f);
      await coverDone(key);
    });
  const pickCand = (c: AlbumCandidate) =>
    withCover(async (key) => {
      await api.setAlbumCoverFrom(key, c.release_id);
      setCands(null);
      await coverDone(key);
    });

  const readOnly = !view?.editable || busy;
  const value = (k: string) => edits[k] ?? view?.values[k] ?? "";
  // 「（複数の値）」は広い欄だけ。曲番号のような狭い欄では空けておく（入りきらないので）。
  const placeholder = (k: string) => (view?.mixed.includes(k) ? t.multipleValues : undefined);
  const set = (k: string, v: string) => setEdits((e) => ({ ...e, [k]: v }));
  const changed = Object.keys(edits).filter((k) => edits[k] !== (view?.values[k] ?? ""));

  const input = (k: string, label: string, className?: string) => (
    <label className={className ? `c-field ${className}` : "c-field"}>
      <input value={value(k)} placeholder={className === "tnum" ? undefined : placeholder(k)} aria-label={label} readOnly={readOnly} onChange={(e) => set(k, e.target.value)} />
    </label>
  );
  const row = ([k, label]: [string, string]) => (
    <div key={k} className="f">
      <span className="k">{label}</span>
      {input(k, label)}
    </div>
  );
  const pair = (label: string, a: string, b: string) => (
    <div className="f">
      <span className="k">{label}</span>
      <span className="nn">
        {input(a, label, "tnum")}
        <span className="sl">/</span>
        {input(b, `${label}（全体）`, "tnum")}
      </span>
    </div>
  );

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      const changes: Record<string, string> = {};
      for (const k of changed) changes[k] = edits[k];
      await api.propsSave(props.album, props.ids, changes);
      props.onSaved();
      props.onClose();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };

  const f = view?.file;
  const sub = view && view.count > 1 ? `${props.title} · ${t.songsN(String(view.count))}` : props.title;

  return (
    <Dialog
      title={props.album ? t.albumInfoTitle : t.songInfoTitle}
      sub={sub}
      width={600}
      busy={busy}
      onClose={props.onClose}
      foot={
        <>
          <span />
          <div className="h8">
            <Button large className="w1" onClick={props.onClose}>{t.cancel}</Button>
            <Button kind="primary" large className="w1" disabled={readOnly || changed.length === 0} onClick={save}>{t.save}</Button>
          </div>
        </>
      }
    >
      <div style={{ marginLeft: -12 }}>
        <Seg<Tab>
          value={tab}
          label={t.propsShow}
          onChange={setTab}
          options={[["general", t.propsGeneral], ["cover", t.propsCover], ...(f ? ([["file", t.propsFile]] as [Tab, string][]) : [])]}
        />
      </div>
      <div className="props-body">
        {!view && !error && <span className="t-sub">…</span>}
        {view && tab === "general" && (
          <form onSubmit={(e) => e.preventDefault()}>
            {MAIN.map(row)}
            {pair(t.fTrack, "track", "track_total")}
            {pair(t.fDisc, "disc", "disc_total")}
            <div className="f">
              <span />
              <Disclosure label={t.sortAndIds}>{MORE.map(row)}</Disclosure>
            </div>
          </form>
        )}
        {view && tab === "cover" && (
          <div className="v16" style={{ paddingTop: 8 }}>
            {cover ? <img src={cover} alt={t.propsCover} style={{ width: 320, height: 320, objectFit: "cover", display: "block" }} /> : <span className="t-sub mute">—</span>}
            {view.album_key && (
              <span className="cvb">
                <Button disabled={coverBusy} onClick={() => void findOnMb()}>{t.findOnMb}</Button>
                <Button disabled={coverBusy} onClick={() => void chooseImage()}>{t.chooseImage}</Button>
              </span>
            )}
            {cands && (
              <div className="cand" role="listbox" aria-label={t.findOnMb}>
                {cands.map((c) => <Candidate key={c.release_id} c={c} on={false} onClick={() => void pickCand(c)} />)}
              </div>
            )}
          </div>
        )}
        {view && tab === "file" && f && (
          <div className="v16">
            <dl className="kvd">
              <dt>{t.location}</dt>
              <dd style={{ wordBreak: "break-all", userSelect: "text" }}>{f.path}</dd>
              <dt>{t.format}</dt>
              <dd>{f.format}</dd>
              {f.bitrate_kbps !== null && (
                <>
                  <dt>{t.bitrate}</dt>
                  <dd className="tnum">{f.bitrate_kbps.toLocaleString()} kbps</dd>
                </>
              )}
              <dt>{t.length}</dt>
              <dd className="tnum">{duration(f.duration_ms / 1000)}</dd>
              <dt>{t.size}</dt>
              <dd className="tnum">{bytesText(f.size)}</dd>
              {f.modified !== null && (
                <>
                  <dt>{t.dateAdded}</dt>
                  <dd>{when(f.modified)}</dd>
                </>
              )}
            </dl>
            <div>
              <Button icon="folder_open" onClick={() => void api.reveal(props.ids.length ? null : props.album, props.ids)}>{t.showInExplorer}</Button>
            </div>
          </div>
        )}
      </div>
      {view && !view.editable && <Message icon="info">{t.wavReadOnly}</Message>}
      {error && <Message error>{error}</Message>}
    </Dialog>
  );
}
