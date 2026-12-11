// アーティストの画面（NewArtist の板）。名前を大きく、よく聴く曲とアルバムを左右に並べる。
import { useEffect, useMemo, useState } from "react";
import { api, type AlbumView, type SongRow } from "./api";
import { AlbumCard } from "./Home";
import { count, duration, lengthText, splitArtists } from "./format";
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
const same = (a: string | null | undefined, b: string) => splitArtists(a).some((x) => x.toLowerCase() === b.toLowerCase());

export function Artist(p: ArtistProps) {
  // アルバムアーティストがこの人のアルバムを、新しい順に。
  const albums = useMemo(
    () => p.albums.filter((a) => same(a.artist, p.name)).sort((x, y) => (y.year ?? "").localeCompare(x.year ?? "")),
    [p.albums, p.name],
  );
  const keys = useMemo(() => new Set(albums.map((a) => a.key)), [albums]);
  const ids = useMemo(() => (p.songs ?? []).filter((s) => keys.has(s.album_key) || same(s.artist, p.name)).map((s) => s.id), [p.songs, keys, p.name]);
  const songs = albums.reduce((n, a) => n + a.tracks, 0);
  const ms = albums.reduce((n, a) => n + a.duration_ms, 0);
  const [top, setTop] = useState<SongRow[]>([]);
  useEffect(() => {
    let alive = true;
    api.mostPlayed(p.name, 5).then((r) => alive && setTop(r), () => alive && setTop([]));
    return () => {
      alive = false;
    };
  }, [p.name]);
  const four = albums.slice(0, 4);
  const titleOf = (key: string) => p.albums.find((a) => a.key === key)?.title ?? "";

  return (
    <main className="main home artist">
      <IconButton icon="arrow_back" label={t.back} className="dim2 abk" onClick={p.onBack} />
      <div className="arh">
        <div className="cv3">
          {four.length >= 4 ? (
            <div className="mix">{four.map((a) => <i key={a.key} style={p.covers[a.key] ? { backgroundImage: `url(${p.covers[a.key]})` } : undefined} />)}</div>
          ) : (
            <i className="one" style={four[0] && p.covers[four[0].key] ? { backgroundImage: `url(${p.covers[four[0].key]})` } : undefined} />
          )}
        </div>
        <div style={{ minWidth: 0 }}>
          <span className="t-cap">{t.artistCap}</span>
          <h1 className="nm3" title={p.name}>{p.name}</h1>
          <span className="t-sub tnum meta">{t.artistMeta(count(albums.length), count(songs), lengthText(ms))}</span>
          <div className="row2">
            <button type="button" className="c-btn primary large" disabled={ids.length === 0} onClick={() => p.onPlayIds(ids, true, p.name)}>
              <Icon name="shuffle" />
              {t.shuffle}
            </button>
            <IconButton icon="more_horiz" label={t.moreActions} className="dim2" onClick={(e) => p.onMore(e, ids)} />
          </div>
        </div>
      </div>
      <div className={top.length > 0 ? "acols" : "acols one"}>
        {top.length > 0 && (
          <section className="atop" aria-label={t.mostPlayed}>
            <h2 className="t-title">{t.mostPlayed}</h2>
            {top.map((s, i) => (
              <div
                key={s.id}
                className="atr"
                role="button"
                tabIndex={0}
                onClick={() => p.onPlayIds(top.slice(i).map((x) => x.id), false, p.name)}
                onKeyDown={(e) => e.key === "Enter" && p.onPlayIds(top.slice(i).map((x) => x.id), false, p.name)}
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
            ))}
          </section>
        )}
        <section className="row">
          <div className="rh">
            <h2 className="t-title">{t.albums}</h2>
            <span className="t-sub tnum">{t.albumsN2(count(albums.length))}</span>
          </div>
          <div className={top.length > 0 ? "strip" : "grid"}>
            {albums.map((a) => <AlbumCard key={a.key} a={a} cover={p.covers[a.key]} onOpen={p.onOpenAlbum} onMenu={p.onAlbumMenu} sub={a.year ?? ""} />)}
          </div>
        </section>
      </div>
    </main>
  );
}
