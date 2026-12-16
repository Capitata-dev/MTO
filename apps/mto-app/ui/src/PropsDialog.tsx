// 曲の情報・アルバムの情報。タブは使わず 1 列に並べる（NewSongInfo の板）：ジャケット、項目、並べ替え用の名前と ID、ファイル。
// 1曲・アルバム全体のどちらでも開く。曲ごとに値が違う項目は「（複数の値）」と出し、触らなければそのまま残す。
import { useEffect, useRef, useState } from "react";
import { api, type AlbumCandidate, type AlbumMatch, type PropsView, type ReviewFile } from "./api";
import { parseTitles } from "./pasteTitles";
import { coverChanged } from "./Library";
import { Candidate, TrackMap, matched } from "./NewSongsReview";
import { openDialog } from "./host";
import { bytesText, duration, when } from "./format";
import { Button, Dialog, Disclosure, Message } from "./ui";
import { t } from "./text";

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

export function PropsDialog(props: { album: string | null; ids: string[]; title: string; onClose: () => void; onSaved: (moved?: { title: string; artist: string }) => void }) {
  const [view, setView] = useState<PropsView | null>(null);
  const [edits, setEdits] = useState<Record<string, string>>({});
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
  const chooseImage = () =>
    withCover(async (key) => {
      const f = await openDialog({ multiple: false, directory: false, filters: [{ name: t.propsCover, extensions: ["jpg", "jpeg", "png", "webp", "bmp", "gif"] }] });
      if (typeof f !== "string") return;
      await api.setAlbumImage(key, f);
      await coverDone(key);
    });
  // MusicBrainz で照合（アルバムのときだけ）。開いているあいだは、項目の代わりに候補を出す。
  const [mb, setMb] = useState(false);
  const [paste, setPaste] = useState(false);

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

  const sub = view && view.count > 1 ? `${props.title} · ${t.songsN(String(view.count))}` : props.title;
  if (mb && view?.album_key)
    return (
      <MbMatch
        albumKey={view.album_key}
        title={props.title}
        sub={sub}
        onBack={() => setMb(false)}
        onClose={props.onClose}
        onApplied={(moved) => {
          props.onSaved(moved);
          props.onClose();
        }}
      />
    );

  if (paste && view?.album_key)
    return (
      <PasteTitles
        albumKey={view.album_key}
        album={view.mixed.includes("album") ? "" : view.values.album ?? ""}
        artist={view.mixed.includes("album_artist") ? "" : view.values.album_artist || view.values.artist || ""}
        sub={sub}
        onBack={() => setPaste(false)}
        onClose={props.onClose}
        onApplied={(moved) => {
          props.onSaved(moved);
          props.onClose();
        }}
      />
    );

  const f = view?.file;

  return (
    <Dialog
      title={props.album ? t.albumInfoTitle : t.songInfoTitle}
      sub={sub}
      width={600}
      busy={busy}
      onClose={props.onClose}
      foot={
        <>
          {view?.album_key && view.editable ? (
            <span className="h8">
              <Button kind="text" className="dim2" onClick={() => setMb(true)}>{t.mbMatch}</Button>
              <Button kind="text" className="dim2" onClick={() => setPaste(true)}>{t.pasteTitles}</Button>
            </span>
          ) : (
            <span />
          )}
          <div className="h8">
            <Button large className="w1" onClick={props.onClose}>{t.cancel}</Button>
            <Button kind="primary" large className="w1" disabled={readOnly || changed.length === 0} onClick={save}>{t.save}</Button>
          </div>
        </>
      }
    >
      <div className="props-body">
        {!view && !error && <span className="t-sub">…</span>}
        {view && view.album_key && (
          <div className="v16" style={{ gap: 8 }}>
            {cover ? <img src={cover} alt={t.propsCover} style={{ width: 160, height: 160, objectFit: "cover", display: "block" }} /> : <span className="t-sub mute">—</span>}
            <span className="cvb">
              <Button disabled={coverBusy} onClick={() => void chooseImage()}>{t.chooseImage}</Button>
            </span>
          </div>
        )}
        {view && (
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
        {view && f && (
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

/** MusicBrainz の候補を選び、曲名・アルバム名などをファイルに書いて、標準の並べ方のフォルダーへ移す。 */
function MbMatch(p: { albumKey: string; title: string; sub: string; onBack: () => void; onClose: () => void; onApplied: (moved: { title: string; artist: string }) => void }) {
  const [m, setM] = useState<AlbumMatch | null>(null);
  const [sel, setSel] = useState(0);
  const [query, setQuery] = useState(p.title);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // 問い合わせは数秒かかり、重なることもある。最後に頼んだものの答えだけを使う。
  const seq = useRef(0);

  const load = (q: string | null) => {
    const n = ++seq.current;
    setLoading(true);
    setError(null);
    api.albumMatch(p.albumKey, q).then(
      (r) => {
        if (n !== seq.current) return;
        setM(r);
        setError(r.lookup_error);
        const best = r.candidates.reduce((b, c, i) => (matched(r, c) > matched(r, r.candidates[b]) ? i : b), 0);
        setSel(best);
        setLoading(false);
      },
      (e) => {
        if (n !== seq.current) return;
        setError(String(e));
        setLoading(false);
      },
    );
  };
  useEffect(() => load(null), []); // eslint-disable-line react-hooks/exhaustive-deps

  const cand = loading ? undefined : m?.candidates[sel];
  const fits = !!cand && !!m && cand.tracks.length === m.files.length;
  const errorText = error && (error.includes("MusicBrainz") ? t.mbOffline : error);

  const apply = async () => {
    if (!cand) return;
    setBusy(true);
    setError(null);
    try {
      await api.albumApply(p.albumKey, cand.release_id);
      coverChanged.dispatchEvent(new CustomEvent("change", { detail: p.albumKey }));
      p.onApplied({ title: cand.title, artist: cand.artist });
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };

  return (
    <Dialog
      title={t.mbMatch}
      sub={p.sub}
      width={600}
      busy={busy}
      onClose={p.onClose}
      foot={
        <>
          <span />
          <div className="h8">
            <Button large className="w1" disabled={busy} onClick={p.onBack}>{t.back}</Button>
            <Button kind="primary" large className="w1" disabled={!fits || busy} onClick={() => void apply()}>{t.apply}</Button>
          </div>
        </>
      }
    >
      <div className="mbm">
        <input
          className="c-input"
          value={query}
          aria-label={t.searchMore}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && load(query.trim() || null)}
        />
        <div className="cand" role="listbox" aria-label={t.candidates}>
          {loading && <span className="t-sub">…</span>}
          {!loading && m?.candidates.map((c, i) => (
            <Candidate key={c.release_id} c={c} on={i === sel} right={t.candSongs(matched(m, c), c.track_count)} onClick={() => setSel(i)} />
          ))}
          {!loading && !error && m?.candidates.length === 0 && <span className="t-sub">{t.noCandidates}</span>}
        </div>
        {m && <TrackMap files={m.files} cand={cand} />}
        {cand && (
          <dl className="kvd">
            <dt>{t.moveTo}</dt>
            <dd style={{ wordBreak: "break-all", userSelect: "text" }}>{cand.folder}</dd>
          </dl>
        )}
      </div>
      {errorText && (
        <Message error>
          {errorText}{" "}
          {!busy && <button type="button" className="c-btn text dim2" onClick={() => load(query.trim() || null)}>{t.tryAgain}</button>}
        </Message>
      )}
    </Dialog>
  );
}

/** 曲名の一覧を貼り付けて、アルバムの曲にまとめて当てはめる。並び順に組み合わせ、移す先を見せてから適用する。 */
function PasteTitles(p: { albumKey: string; album: string; artist: string; sub: string; onBack: () => void; onClose: () => void; onApplied: (moved: { title: string; artist: string }) => void }) {
  const [album, setAlbum] = useState(p.album);
  const [artist, setArtist] = useState(p.artist);
  const [text, setText] = useState("");
  const [files, setFiles] = useState<ReviewFile[] | null>(null);
  const [folder, setFolder] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const titles = parseTitles(text);
  const key = JSON.stringify([album, artist, titles]);
  const seq = useRef(0);

  // 移す先は、入力が止まってから少し待って問い合わせる。
  useEffect(() => {
    const n = ++seq.current;
    const h = window.setTimeout(() => {
      api.albumPastePlan(p.albumKey, album, artist, titles).then(
        (r) => n === seq.current && (setFiles(r.files), setFolder(r.folder)),
        (e) => n === seq.current && setError(String(e)),
      );
    }, files ? 250 : 0);
    return () => window.clearTimeout(h);
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps

  const cand: AlbumCandidate | undefined = titles.length
    ? { release_id: "", title: album, artist, date: null, country: null, track_count: titles.length, tracks: titles.map((title, i) => ({ disc: 1, number: i + 1, title, artist, length_ms: null })) }
    : undefined;
  const fits = !!files && titles.length === files.length && !!album.trim() && !!artist.trim();

  const apply = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.albumPasteApply(p.albumKey, album, artist, titles);
      p.onApplied({ title: album.trim(), artist: artist.trim() });
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };

  return (
    <Dialog
      title={t.pasteTitles}
      sub={p.sub}
      width={600}
      busy={busy}
      onClose={p.onClose}
      foot={
        <>
          <span />
          <div className="h8">
            <Button large className="w1" disabled={busy} onClick={p.onBack}>{t.back}</Button>
            <Button kind="primary" large className="w1" disabled={!fits || busy} onClick={() => void apply()}>{t.apply}</Button>
          </div>
        </>
      }
    >
      <div className="mbm">
        <div className="props-body pst">
          <form onSubmit={(e) => e.preventDefault()}>
            <div className="f">
              <span className="k">{t.fAlbum}</span>
              <label className="c-field"><input value={album} aria-label={t.fAlbum} onChange={(e) => setAlbum(e.target.value)} /></label>
            </div>
            <div className="f">
              <span className="k">{t.fAlbumArtist}</span>
              <label className="c-field"><input value={artist} aria-label={t.fAlbumArtist} onChange={(e) => setArtist(e.target.value)} /></label>
            </div>
          </form>
        </div>
        <textarea className="pta" value={text} placeholder={t.pasteHint} aria-label={t.pasteTitles} rows={6} onChange={(e) => setText(e.target.value)} />
        {files && <TrackMap files={files} cand={cand} />}
        {fits && folder && (
          <dl className="kvd">
            <dt>{t.moveTo}</dt>
            <dd style={{ wordBreak: "break-all", userSelect: "text" }}>{folder}</dd>
          </dl>
        )}
      </div>
      {files && titles.length > 0 && titles.length !== files.length && <Message icon="info">{t.pasteCount(titles.length, files.length)}</Message>}
      {error && <Message error>{error}</Message>}
    </Dialog>
  );
}
