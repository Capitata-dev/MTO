// アーティストの画面（NewArtist の板）。名前を大きく、よく聴く曲とアルバムを左右に並べる。
import { useEffect, useMemo, useState } from "react";
import { api, type AlbumView, type SongRow } from "./api";
import { AlbumCard } from "./Home";
import { count, duration, lengthText, peopleOf, sameName, splitArtists } from "./format";
import { Icon, IconButton } from "./ui";
import { t } from "./text";

type Covers = Record<string, string | null | undefined>;

export interface ArtistProps {
  name: string;
  albums: AlbumView[];
  songs: SongRow[] | null;
  covers: Covers;
  onBack: () => void;
  onOpenAlbum: (key: string) => void;
  onAlbumMenu: (e: React.MouseEvent, key: string) => void;
  onTrackMenu: (e: React.MouseEvent, id: string, title: string) => void;
  onMore: (e: React.MouseEvent, ids: string[]) => void;
  onPlayIds: (ids: string[], shuffle: boolean, from: string) => void;
}

// 「A feat. B」のように何人かまとめた名前でも、1 人ずつに分けて比べる。
// 全角・半角やひらがな・カタカナの違いは同じ人とみなす。
const same = (a: string | null | undefined, b: string) => splitArtists(a).some((x) => sameName(x, b));
/** 曲にこの人が関わっているか（アーティストか作曲者のどれか 1 人）。 */
const inSong = (s: SongRow, name: string) => peopleOf(s).some((x) => sameName(x, name));

export function Artist(p: ArtistProps) {
  // アルバムアーティストがこの人のアルバムを、新しい順に。
  const albums = useMemo(
    () => p.albums.filter((a) => same(a.artist, p.name)).sort((x, y) => (y.year ?? "").localeCompare(x.year ?? "")),
    [p.albums, p.name],
  );
  const keys = useMemo(() => new Set(albums.map((a) => a.key)), [albums]);
  // 自分のアルバムの外で、アーティスト（feat. など）か作曲者として関わっている曲。アルバムがなくても、ここに並ぶ。
  const others = useMemo(() => (p.songs ?? []).filter((s) => !keys.has(s.album_key) && inSong(s, p.name)), [p.songs, keys, p.name]);
  const ids = useMemo(() => [...(p.songs ?? []).filter((s) => keys.has(s.album_key)), ...others].map((s) => s.id), [p.songs, keys, others]);
  const songs = albums.reduce((n, a) => n + a.tracks, 0) + others.length;
  const ms = albums.reduce((n, a) => n + a.duration_ms, 0) + others.reduce((n, s) => n + s.duration_ms, 0);
  const [top, setTop] = useState<SongRow[]>([]);
  useEffect(() => {
    let alive = true;
    api.mostPlayed(p.name, 5).then((r) => alive && setTop(r), () => alive && setTop([]));
    return () => {
      alive = false;
    };
  }, [p.name]);
  // ジャケット：自分のアルバム。なければ、関わった曲の入っているアルバム。
  const four = (albums.length ? albums.map((a) => a.key) : [...new Set(others.map((s) => s.album_key))]).slice(0, 4);
  const titleOf = (key: string) => p.albums.find((a) => a.key === key)?.title ?? "";

  // 曲の行。押すとその曲から、同じ並びの残りを続けて流す。
  const row = (s: SongRow, i: number, list: SongRow[]) => (
    <div
      key={s.id}
      className="atr"
      role="button"
      tabIndex={0}
      onClick={() => p.onPlayIds(list.slice(i).map((x) => x.id), false, p.name)}
      onKeyDown={(e) => e.key === "Enter" && p.onPlayIds(list.slice(i).map((x) => x.id), false, p.name)}
      onContextMenu={(e) => {
        e.preventDefault();
        p.onTrackMenu(e, s.id, s.title);
      }}
    >
      <span className="n tnum">{i + 1}</span>
      <span className="ellipsis">{s.title}</span>
      <span className="s">{s.album || titleOf(s.album_key)}</span>
      <span className="d tnum">{duration(s.duration_ms / 1000)}</span>
      <button
        type="button"
        className="c-btn icon dim2"
        aria-label={t.moreActions}
        title={t.moreActions}
        onClick={(e) => {
          e.stopPropagation();
          p.onTrackMenu(e, s.id, s.title);
        }}
      >
        <Icon name="more_horiz" size={18} />
      </button>
    </div>
  );

  return (
    <main className="main home artist">
      <IconButton icon="arrow_back" label={t.back} className="dim2 abk" onClick={p.onBack} />
      <div className="arh">
        <div className="cv3">
          {four.length >= 4 ? (
            <div className="mix">{four.map((k) => <i key={k} style={p.covers[k] ? { backgroundImage: `url(${p.covers[k]})` } : undefined} />)}</div>
          ) : (
            <i className="one" style={four[0] && p.covers[four[0]] ? { backgroundImage: `url(${p.covers[four[0]]})` } : undefined} />
          )}
        </div>
        <div style={{ minWidth: 0 }}>
          <span className="t-cap">{t.artistCap}</span>
          <h1 className="nm3" title={p.name}>{p.name}</h1>
          <span className="t-sub tnum meta">{albums.length ? t.artistMeta(count(albums.length), count(songs), lengthText(ms)) : [t.songsN(count(songs)), lengthText(ms)].join(" · ")}</span>
          <div className="row2">
            <button type="button" className="c-btn primary large" disabled={ids.length === 0} onClick={() => p.onPlayIds(ids, true, p.name)}>
              <Icon name="shuffle" />
              {t.shuffle}
            </button>
            <IconButton icon="more_horiz" label={t.moreActions} className="dim2" onClick={(e) => p.onMore(e, ids)} />
          </div>
        </div>
      </div>
      <div className={top.length > 0 && (albums.length > 0 || others.length > 0) ? "acols" : "acols one"}>
        {top.length > 0 && (
          <section className="atop" aria-label={t.mostPlayed}>
            <h2 className="rt">{t.mostPlayed}</h2>
            {top.map((s, i) => row(s, i, top))}
          </section>
        )}
        {albums.length > 0 && <section className="row">
          <div className="rh">
            <h2 className="rt">{t.albums}</h2>
            <span className="t-sub tnum">{t.albumsN2(count(albums.length))}</span>
          </div>
          <div className={top.length > 0 ? "strip" : "grid"}>
            {albums.map((a) => <AlbumCard key={a.key} a={a} cover={p.covers[a.key]} onOpen={p.onOpenAlbum} onMenu={p.onAlbumMenu} sub={a.year ?? ""} />)}
          </div>
        </section>}
        {others.length > 0 && (
          <section className="atop" aria-label={t.songsTable}>
            <div className="rh">
              <h2 className="rt">{t.songsTable}</h2>
              <span className="t-sub tnum">{t.songsN(count(others.length))}</span>
            </div>
            {others.map((s, i) => row(s, i, others))}
          </section>
        )}
      </div>
    </main>
  );
}
