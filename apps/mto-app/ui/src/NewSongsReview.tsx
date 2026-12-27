// 増えた曲の確認（右半分）。自動で当てはめられなかったフォルダーを1枚ずつ、
// MusicBrainz の候補から選んでもらう。デザイン案の NewFolderReview の板と同じ。
import { useEffect, useRef, useState } from "react";
import { api, isCddb, type AlbumCandidate, type NewAlbum, type NewSongs, type Review, type ReviewFile } from "./api";
import { count, duration } from "./format";
import { Icon } from "./ui";
import { t } from "./text";

/** 長さの差がこれ以上なら黄色で出す。 */
const TOLERANCE_MS = 3000;

/** 長さが合う曲の数。 */
export function matched(r: { files: ReviewFile[] }, c: AlbumCandidate) {
  return r.files.filter((f, i) => {
    const l = c.tracks[i]?.length_ms;
    return l != null && Math.abs(l - f.duration_ms) < TOLERANCE_MS;
  }).length;
}

export function NewSongsReview(p: {
  root: string;
  items: NewAlbum[];
  index: number;
  cover: string | null | undefined;
  onSkip: () => void;
  onApplied: (v: NewSongs) => void;
  onClose: () => void;
}) {
  const item = p.items[p.index];
  const [review, setReview] = useState<Review | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [sel, setSel] = useState(0);
  const [query, setQuery] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(true);
  // 問い合わせは数秒かかり、重なることもある。最後に頼んだものの答えだけを使う。
  const seq = useRef(0);
  const lastQuery = useRef<string | null>(null);

  const load = (q: string | null) => {
    const n = ++seq.current;
    lastQuery.current = q;
    setLoading(true);
    setError(null);
    api.reviewCandidates(item.folder, q).then(
      (r) => {
        if (n !== seq.current) return;
        // 問い合わせに失敗しても、曲の一覧は出す。
        setReview(r);
        setError(r.lookup_error);
        // いちばん合う候補を選んでおく。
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
  useEffect(() => {
    setReview(null);
    setQuery(null);
    load(null);
  }, [item.folder]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && p.onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [p.onClose]); // eslint-disable-line react-hooks/exhaustive-deps

  const sep = p.root.includes("\\") ? "\\" : "/";
  const path = item.path ?? `${p.root}${sep}${item.folder.split("/").join(sep)}`;
  const cand = loading ? undefined : review?.candidates[sel];
  // MusicBrainz に断られたときは、技術的な理由は出さずに短く知らせる。
  const errorText = error && (error.includes("MusicBrainz") ? t.mbOffline : error);

  const apply = async () => {
    if (!cand) return;
    setBusy(true);
    try {
      p.onApplied(await api.applyCandidate(item.folder, cand.release_id));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="dv nsr">
      <div className="dvh">
        <div className="ph" style={p.cover ? { backgroundImage: `url(${p.cover})` } : undefined}>{!p.cover && <Icon name="album" size={32} />}</div>
        <div style={{ flex: 1, minWidth: 0 }}>
          <span className="t-cap"><span className="mk" />{t.reviewCap(p.index + 1, p.items.length)}</span>
          <div className="nm">{item.title}</div>
          <div className="st"><span className="t-sub tnum" title={path}>{t.pathSongs(path, count(item.songs))}</span></div>
        </div>
        <button type="button" className="c-btn icon dim2" aria-label={t.close} title={t.close} onClick={p.onClose}><Icon name="close" /></button>
      </div>

      <div>
        <p className="stl cnh">
          {t.candidates}
          {review && !loading && !error && <span className="tnum">{review.candidates.length}</span>}
          <button type="button" className="c-btn text dim2" onClick={() => setQuery(query === null ? item.title : null)}>{t.searchMore}</button>
        </p>
        {query !== null && (
          <input
            className="c-input nsq"
            autoFocus
            value={query}
            aria-label={t.searchMore}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && load(query.trim() || null)}
          />
        )}
        <div className="cand" role="listbox" aria-label={t.candidates}>
          {loading && <span className="t-sub">…</span>}
          {!loading && review?.candidates.map((c, i) => (
            <Candidate key={c.release_id} c={c} on={i === sel} right={t.candSongs(matched(review, c), c.track_count)} onClick={() => setSel(i)} />
          ))}
          {!loading && errorText && (
            <span className="t-sub err">
              {errorText}{" "}
              <button type="button" className="c-btn text dim2" onClick={() => load(lastQuery.current)}>{t.tryAgain}</button>
            </span>
          )}
          {!loading && !error && review?.candidates.length === 0 && <span className="t-sub">{t.noCandidates}</span>}
        </div>
      </div>

      <div className="dvb">
        <p className="stl">{t.tracksCap}</p>
        <TrackMap files={review?.files ?? []} cand={cand} />
      </div>

      <div className="foot">
        <button type="button" className="c-btn text dim2" onClick={p.onSkip}>{t.skip}</button>
        <span style={{ flex: 1 }} />
        <button type="button" className="c-btn primary large w1" disabled={!cand || busy} onClick={() => void apply()}>{t.apply}</button>
      </div>
    </div>
  );
}

/** 曲のファイルと候補の曲名を並べる。長さが合わない曲は黄色。 */
export function TrackMap({ files, cand }: { files: ReviewFile[]; cand: AlbumCandidate | undefined }) {
  return (
    <div className="map">
      {files.map((f, i) => {
        const ct = cand?.tracks[i];
        const diff = ct?.length_ms != null ? ct.length_ms - f.duration_ms : null;
        const off = diff != null && Math.abs(diff) >= TOLERANCE_MS;
        return (
          <div key={f.id} className={off ? "x" : undefined}>
            <span className="tnum n">{i + 1}</span>
            <span className="f" title={f.file}>{f.file}</span>
            <Icon name="arrow_forward" size={14} />
            <span className="t" title={ct?.title}>{ct?.title ?? "—"}</span>
            <span className="d tnum">{off ? `${diff! > 0 ? "+" : "−"}${duration(Math.round(Math.abs(diff!) / 1000))}` : duration(Math.round((ct?.length_ms ?? f.duration_ms) / 1000))}</span>
          </div>
        );
      })}
    </div>
  );
}

/** 候補の1行（ジャケット・名前・アーティストなど）。right は右端の値。 */
export function Candidate({ c, on, right, onClick }: { c: AlbumCandidate; on: boolean; right?: string; onClick: () => void }) {
  const [cover, setCover] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    api.candidateCover(c.release_id).then((u) => alive && setCover(u), () => undefined);
    return () => {
      alive = false;
    };
  }, [c.release_id]);
  const meta = [isCddb(c.release_id) && "CDDB", c.artist, c.date?.slice(0, 4), t.songsN(count(c.track_count)), c.country].filter(Boolean).join(" · ");
  return (
    <button type="button" role="option" aria-selected={on} className={on ? "on" : undefined} onClick={onClick}>
      <i style={cover ? { backgroundImage: `url(${cover})` } : undefined} />
      <span style={{ minWidth: 0 }}>
        <span className="t">{c.title}</span>
        <span className="a">{meta}</span>
      </span>
      {right && <span className="p tnum">{right}</span>}
    </button>
  );
}
