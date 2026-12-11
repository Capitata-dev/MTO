// 上のバーの検索の、曲の候補。入れた言葉が曲名に合えば、検索の欄のすぐ下に並べる。
// 下の矢印で候補に移る。押すとアルバムを開き、ダブルクリックか Enter で再生、右クリックで曲のメニュー。
// Esc か外を押すと閉じる。
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { SongRow } from "./api";
import { duration, splitArtists } from "./format";
import { Icon } from "./ui";
import { t } from "./text";

const MAX = 100;

export function SearchSongs(props: {
  query: string;
  songs: SongRow[] | null;
  covers: Record<string, string | null>;
  onOpen: (s: SongRow) => void;
  onPlay: (s: SongRow) => void;
  onMenu: (e: React.MouseEvent, s: SongRow) => void;
  onOpenArtist: (name: string) => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const timer = useRef<number | null>(null);
  const q = props.query.trim().toLowerCase();
  // 曲名か、アーティスト（1 人ずつに分けた名前）に合う曲。合ったアーティストは上に並べる。
  const artistsOf = (s: SongRow) => splitArtists(s.artist);
  const found = q && props.songs ? props.songs.filter((s) => s.title.toLowerCase().includes(q) || artistsOf(s).some((a) => a.toLowerCase().includes(q))).slice(0, MAX) : [];
  const artists = q && props.songs
    ? [...new Map(props.songs.flatMap(artistsOf).filter((a) => a.toLowerCase().includes(q)).map((a) => [a.toLowerCase(), a])).values()].slice(0, 5)
    : [];

  // 言葉を変えたら開き直す。
  useEffect(() => setOpen(!!q), [q]);

  useEffect(() => {
    if (!open) return;
    const down = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", down);
    return () => document.removeEventListener("mousedown", down);
  }, [open]);

  const rows = () => [...(ref.current?.querySelectorAll<HTMLButtonElement>(".sr .row") ?? [])];
  const key = (e: React.KeyboardEvent) => {
    if (e.key === "Escape" && open) {
      e.preventDefault();
      setOpen(false);
      ref.current?.querySelector("input")?.focus();
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const all = rows();
    if (!all.length) return;
    const i = all.indexOf(document.activeElement as HTMLButtonElement);
    if (i < 0 && e.key === "ArrowUp") return;
    e.preventDefault();
    if (i < 0) setOpen(true);
    if (e.key === "ArrowUp" && i === 0) {
      ref.current?.querySelector("input")?.focus();
      return;
    }
    all[Math.max(0, Math.min(all.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))]?.focus();
  };

  const close = () => setOpen(false);
  return (
    <div ref={ref} className="search-wrap" onKeyDown={key} onFocus={() => q && setOpen(true)}>
      {props.children}
      {open && (found.length > 0 || artists.length > 0) && (
        <div className="c-menu sr" role="listbox" aria-label={t.songsTable}>
          {artists.map((a) => (
            <button
              key={`ar:${a}`}
              type="button"
              className="row ar1"
              role="option"
              aria-selected={false}
              onClick={() => {
                close();
                props.onOpenArtist(a);
              }}
            >
              <span className="ic"><Icon name="person" size={20} /></span>
              <span className="tt">{a}</span>
            </button>
          ))}
          {found.map((s) => {
            const url = props.covers[s.album_key];
            return (
              <button
                key={s.id}
                type="button"
                className="row"
                role="option"
                aria-selected={false}
                onClick={() => {
                  if (timer.current) window.clearTimeout(timer.current);
                  // ダブルクリックと分けるため、少し待ってからアルバムを開く。
                  timer.current = window.setTimeout(() => {
                    timer.current = null;
                    close();
                    props.onOpen(s);
                  }, 250);
                }}
                onDoubleClick={() => {
                  if (timer.current) window.clearTimeout(timer.current);
                  timer.current = null;
                  close();
                  props.onPlay(s);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    close();
                    props.onPlay(s);
                  }
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  close();
                  props.onMenu(e, s);
                }}
              >
                <i style={url ? { backgroundImage: `url(${url})` } : undefined} />
                <span style={{ minWidth: 0 }}>
                  <span className="tt" title={s.title}>{s.title}</span>
                  <span className="ar" title={`${s.artist} · ${s.album}`}>{s.artist} · {s.album}</span>
                </span>
                <span className="t-sub tnum">{duration(s.duration_ms / 1000)}</span>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
