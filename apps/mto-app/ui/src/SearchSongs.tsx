// 上のバーの検索の候補。入れた言葉に合うアーティスト（作曲者も）・アルバム・曲を、検索の欄のすぐ下に並べる。
// 曲は曲名・アーティスト・アルバム・作曲者・ジャンル・年のどこかに合えば出る。言葉を空白で区切ると、どれにも合う物だけ。
// 下の矢印で候補に移る。押すとアルバムを開き、ダブルクリックか Enter で再生、右クリックで曲のメニュー。
// Esc か外を押すと閉じる。
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { AlbumView, SongRow } from "./api";
import { duration, matches, norm, peopleOf, splitArtists } from "./format";
import { Icon } from "./ui";
import { t } from "./text";

const MAX = 100;

export function SearchSongs(props: {
  query: string;
  songs: SongRow[] | null;
  albums: AlbumView[];
  covers: Record<string, string | null>;
  onOpen: (s: SongRow) => void;
  onPlay: (s: SongRow) => void;
  onMenu: (e: React.MouseEvent, s: SongRow) => void;
  onOpenArtist: (name: string) => void;
  onOpenAlbum: (key: string) => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const timer = useRef<number | null>(null);
  const q = props.query.trim();
  const found = q && props.songs
    ? props.songs.filter((s) => matches(q, [s.title, s.artist, s.album, s.composer, s.genre, s.year])).slice(0, MAX)
    : [];
  // 人の名前は、曲のアーティスト・作曲者・アルバムアーティストを 1 人ずつに分けて比べる。名前で始まる人を上に。
  const artists = (() => {
    if (!q || !props.songs) return [];
    const names = new Map<string, string>();
    for (const n of [...props.songs.flatMap(peopleOf), ...props.albums.flatMap((a) => splitArtists(a.artist))]) {
      const k = norm(n).trim();
      if (k && !names.has(k) && matches(q, [n])) names.set(k, n);
    }
    const head = norm(q).trim();
    return [...names.entries()].sort(([a], [b]) => Number(!a.startsWith(head)) - Number(!b.startsWith(head)) || a.length - b.length).map(([, n]) => n).slice(0, 5);
  })();
  const albums = q ? props.albums.filter((a) => matches(q, [a.title, a.artist, a.genre, a.year])).slice(0, 5) : [];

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
      {open && (found.length > 0 || artists.length > 0 || albums.length > 0) && (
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
          {albums.map((a) => {
            const url = props.covers[a.key];
            return (
              <button
                key={`al:${a.key}`}
                type="button"
                className="row"
                role="option"
                aria-selected={false}
                onClick={() => {
                  close();
                  props.onOpenAlbum(a.key);
                }}
              >
                <i style={url ? { backgroundImage: `url(${url})` } : undefined} />
                <span style={{ minWidth: 0 }}>
                  <span className="tt" title={a.title}>{a.title}</span>
                  <span className="ar" title={a.artist}>{[t.albumCapNoYear, a.artist].filter(Boolean).join(" · ")}</span>
                </span>
                <span />
              </button>
            );
          })}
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
