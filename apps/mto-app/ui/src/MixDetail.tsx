// おすすめのまとめ（すべての曲・最近追加した曲・しばらく聴いていない曲）。押してもすぐには流さず、
// プレイリストと同じように曲の一覧を開く。並びはアルバムの画面と同じ：左にジャケット（2×2）と再生の操作、右に曲の一覧。
import { count, duration, minutesOf } from "./format";
import type { SongRow } from "./api";
import { Icon, IconButton, ttlClass, useFade } from "./ui";
import { t } from "./text";
import { startDrag } from "./drag";

export function MixDetail(props: {
  title: string;
  songs: SongRow[];
  covers: Record<string, string | null>;
  /** 「すべての曲をシャッフル」のように、まぜて流すのが本来のまとめ。 */
  shuffle: boolean;
  playingId: string | null;
  onBack: () => void;
  /** 一覧の順で index の曲から流す。 */
  onPlay: (index: number) => void;
  onShuffle: () => void;
  onMenu: (e: React.MouseEvent, id: string, title: string) => void;
  onProps: (id: string, title: string) => void;
}) {
  const heroFade = useFade<HTMLElement>();
  const listFade = useFade<HTMLElement>();
  const keys = [...new Set(props.songs.map((s) => s.album_key))].slice(0, 4);
  const minutes = minutesOf(props.songs.reduce((n, s) => n + s.duration_ms, 0));
  const has = props.songs.length > 0;

  return (
    <div className="paged">
      <div className="backbar"><IconButton icon="arrow_back" label={t.back} onClick={props.onBack} /></div>
      <div className="pg alp">
        <section ref={heroFade} className="hero" aria-label={t.playlistInfo}>
          <div className="big mx4" aria-hidden="true">
            {[0, 1, 2, 3].map((i) => {
              const url = keys[i] ? props.covers[keys[i]] : null;
              return <i key={i} style={url ? { backgroundImage: `url("${url}")` } : undefined} />;
            })}
          </div>
          <div className="meta">
            <span className="t-cap">{t.mixCap}</span>
            <h1 className={ttlClass(props.title)}>{props.title}</h1>
            <span className="t-sub sub1 tnum">{[t.songsN(count(props.songs.length)), t.minutes(count(minutes))].join(" · ")}</span>
            <div className="row2">
              {props.shuffle ? (
                <button type="button" className="c-btn primary large" disabled={!has} onClick={props.onShuffle}>
                  <Icon name="shuffle" />
                  {t.shuffle}
                </button>
              ) : (
                <>
                  <button type="button" className="c-btn primary large" disabled={!has} onClick={() => props.onPlay(0)}>
                    <Icon name="play_arrow" />
                    {t.play}
                  </button>
                  <IconButton icon="shuffle" label={t.shuffle} disabled={!has} onClick={props.onShuffle} />
                </>
              )}
            </div>
          </div>
        </section>

        <section ref={listFade} className="tc" aria-label={t.songsTable}>
          {props.songs.map((s, i) => {
            const now = s.id === props.playingId;
            return (
              <div
                key={s.id}
                className={now ? "tr on" : "tr"}
                tabIndex={0}
                onPointerDown={(e) => startDrag(e, { kind: "song", id: s.id, label: s.title, cover: props.covers[s.album_key] })}
                aria-current={now ? "true" : undefined}
                onDoubleClick={() => props.onPlay(i)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  props.onMenu(e, s.id, s.title);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && e.altKey) {
                    e.preventDefault();
                    props.onProps(s.id, s.title);
                  } else if (e.key === "Enter") {
                    e.preventDefault();
                    props.onPlay(i);
                  }
                }}
              >
                {now ? (
                  <span className="n eq" role="img" aria-label={t.nowPlaying}><Icon name="graphic_eq" size={16} /></span>
                ) : (
                  <span className="n tnum">{i + 1}</span>
                )}
                <span className="ellipsis" title={s.title}>{s.title}</span>
                <span className="s" title={`${s.artist} · ${s.album}`}>{s.artist}</span>
                <span className="d tnum">{duration(s.duration_ms / 1000)}</span>
                <IconButton icon="more_horiz" label={t.moreActions} className="rm" onClick={(e) => props.onMenu(e, s.id, s.title)} />
              </div>
            );
          })}
        </section>
      </div>
    </div>
  );
}
