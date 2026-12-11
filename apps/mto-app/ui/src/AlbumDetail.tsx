// アルバム：左に大きなジャケットと名前・再生の操作、右に曲の一覧。背景にはジャケットの色をうっすら敷く。
// 機器の欄を開いているときは、ジャケットを小さくして上に、曲の一覧を下に置く。
// 形式・場所などの細かい情報は「アルバムの情報」（ほかの操作 › プロパティ）に寄せる。
import { useEffect, useState } from "react";
import { api, type AlbumDetail as Detail, type AlbumView } from "./api";
import { count, duration, minutesOf } from "./format";
import { useTint } from "./NowPlaying";
import { Icon, IconButton, Message, ttlClass, useFade } from "./ui";
import { t } from "./text";
import { startDrag } from "./drag";
import { flyToBar } from "./motion";

export function AlbumDetail(props: {
  album: AlbumView;
  cover: string | null | undefined;
  onBack: () => void;
  onOpenArtist?: (name: string) => void;
  /** 右クリック（メニューキー）と「ほかの操作」。曲は id、アルバムは null。 */
  onMenu: (e: React.MouseEvent, trackId: string | null, title: string) => void;
  /** Alt+Enter（プロパティ）。 */
  onProps: (trackId: string | null, title: string) => void;
  /** アルバムの曲順で、index の曲から再生する。 */
  onPlay: (index: number) => void;
  onShuffle: (ids: string[]) => void;
  onAddToPlaylist: (e: React.MouseEvent) => void;
  playingId: string | null;
}) {
  const { album } = props;
  const [detail, setDetail] = useState<Detail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const tint = useTint(props.cover);
  const heroFade = useFade<HTMLElement>();
  const listFade = useFade<HTMLElement>();

  useEffect(() => {
    setDetail(null);
    setError(null);
    api.albumDetail(album.key).then(setDetail, (e) => setError(String(e)));
  }, [album.key]);

  const meta = [t.songsN(count(album.tracks)), t.minutes(count(minutesOf(album.duration_ms))), ...(detail?.formats ?? [])].join(" · ");
  const coverMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    props.onMenu(e, null, album.title);
  };

  return (
    <div className="paged" style={tint ? ({ "--tint": tint } as React.CSSProperties) : undefined}>
      <div className="backbar"><IconButton icon="arrow_back" label={t.back} onClick={props.onBack} /></div>
      <div className="pg alp">
        <section ref={heroFade} className="hero" aria-label={t.albumInfo}>
          <div
            className="big"
            data-cover
            tabIndex={0}
            role="img"
            aria-label={album.title}
            style={props.cover ? { backgroundImage: `url("${props.cover}")` } : undefined}
            onContextMenu={coverMenu}
            onKeyDown={(e) => {
              if (e.key === "Enter" && e.altKey) {
                e.preventDefault();
                props.onProps(null, album.title);
              }
            }}
          >
            {!props.cover && <Icon name="album" size={48} />}
          </div>
          <div className="meta">
            <span className="t-cap">{album.year ? t.albumCap(album.year) : t.albumCapNoYear}</span>
            <h1 className={ttlClass(album.title)}>{album.title}</h1>
            <button type="button" className="art lnk" onClick={() => props.onOpenArtist?.(album.artist)}>{album.artist}</button>
            <span className="t-sub sub1 tnum">{meta}</span>
            <div className="row2">
              <button type="button" className="c-btn primary large" disabled={!detail?.tracks.length} onClick={() => {
                flyToBar(document.querySelector<HTMLElement>("[data-cover]"));
                props.onPlay(0);
              }}>
                <Icon name="play_arrow" />
                {t.play}
              </button>
              <IconButton icon="shuffle" label={t.shuffle} disabled={!detail?.tracks.length} onClick={() => detail && props.onShuffle(detail.tracks.map((tr) => tr.id))} />
              <IconButton icon="playlist_add" label={t.addToPlaylist} onClick={props.onAddToPlaylist} />
              <IconButton icon="more_horiz" label={t.moreActions} onClick={(e) => props.onMenu(e, null, album.title)} />
            </div>
          </div>
        </section>

        <section ref={listFade} className="tc" aria-label={t.songsTable}>
          {error && <div className="tr"><span /><Message error>{error}</Message></div>}
          {detail?.tracks.map((tr, i) => {
            const now = tr.id === props.playingId;
            return (
              <div
                key={tr.id}
                className={now ? "tr on" : "tr"}
                tabIndex={0}
                onPointerDown={(e) => startDrag(e, { kind: "song", id: tr.id, label: tr.title, cover: props.cover })}
                aria-current={now ? "true" : undefined}
                onDoubleClick={() => props.onPlay(i)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  props.onMenu(e, tr.id, tr.title);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && e.altKey) {
                    e.preventDefault();
                    props.onProps(tr.id, tr.title);
                  } else if (e.key === "Enter") {
                    e.preventDefault();
                    props.onPlay(i);
                  }
                }}
              >
                {now ? (
                  <span className="n eq" role="img" aria-label={t.nowPlaying}><Icon name="graphic_eq" size={16} /></span>
                ) : (
                  <span className="n tnum">{tr.no ?? ""}</span>
                )}
                <span className="ellipsis" title={tr.title}>{tr.title}</span>
                <span className="s" title={tr.artist ?? ""}>{tr.artist ?? ""}</span>
                <span className="d tnum">{duration(tr.duration_ms / 1000)}</span>
                <IconButton icon="more_horiz" label={t.moreActions} className="rm" onClick={(e) => props.onMenu(e, tr.id, tr.title)} />
              </div>
            );
          })}
        </section>
      </div>
    </div>
  );
}
