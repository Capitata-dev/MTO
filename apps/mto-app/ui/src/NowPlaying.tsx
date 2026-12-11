// 再生中の画面（新しい構成）。左に大きなジャケットと曲名、その下に再生位置と操作。右に再生待ち。
// 下の再生のバーの曲名を押すと開き、左上の閉じる・Esc・ジャケットを押すと閉じる。
// デザイン案の NewNowPlaying の板と同じ。
import { useEffect, useRef, useState } from "react";
import { api, type AlbumView, type PlayerView, type QueueItem, type QueueView, type Repeat } from "./api";
import { seekKeys, VolumeButton } from "./PlayBar";
import { count, duration, minutesOf } from "./format";
import { Icon, IconButton } from "./ui";
import { ArtistLinks } from "./ArtistLinks";
import { Marquee } from "./Marquee";
import { t } from "./text";
import { startDrag, useDropTarget } from "./drag";

const nextRepeat: Record<Repeat, Repeat> = { off: "all", all: "one", one: "off" };

export interface NowPlayingProps {
  view: PlayerView;
  album: AlbumView | undefined;
  covers: Record<string, string | null>;
  /** 今流しているアルバムやプレイリストの名前（再生待ちの「{name} から」）。 */
  source: string | null;
  onChange: (v: PlayerView) => void;
  onClose: () => void;
  onOpenAlbum: (key: string) => void;
  onTrackMenu: (e: React.MouseEvent, id: string, title: string) => void;
  onAddToPlaylist: (e: React.MouseEvent, id: string, title: string) => void;
  favorites: Set<string>;
  onOpenArtist: (name: string) => void;
  onFavorite: (id: string, on: boolean) => void;
}

export function NowPlaying(p: NowPlayingProps) {
  const v = p.view;
  const run = (x: Promise<PlayerView | null>) => void x.then((r) => r && p.onChange(r)).catch(console.error);
  const [queueOpen, setQueueOpen] = useState(true);
  const queue = useQueue(v.id, v.shuffle, v.repeat);
  const cover = v.album_key ? p.covers[v.album_key] : null;
  const tint = useTint(cover);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && p.onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [p.onClose]); // eslint-disable-line react-hooks/exhaustive-deps

  const len = Math.max(1, v.len_ms);
  const ratio = Math.min(1, v.pos_ms / len);
  const seek = (e: React.MouseEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    run(api.playerSeek(Math.round(((e.clientX - r.left) / r.width) * v.len_ms)));
  };
  const rate = v.rate ? fmtKhz(v.rate) : null;
  const id = v.id ?? "";
  const fav = p.favorites.has(id);

  return (
    <div className={queueOpen ? "stg" : "stg solo"} style={tint ? ({ "--tint": tint } as React.CSSProperties) : undefined}>
      <div className="lft2">
        <div className="hd2">
          <button type="button" className="c-btn icon dim2" aria-label={t.closeNowPlaying} title={t.closeNowPlayingTip} onClick={p.onClose}>
            <Icon name="expand_more" />
          </button>
        </div>
        <div className="hro">
          <button type="button" className="cv" style={cover ? { backgroundImage: `url(${cover})` } : undefined} aria-label={t.closeNowPlaying} onClick={p.onClose}>
            {!cover && <Icon name="album" size={64} />}
            <span className="cvx"><Icon name="expand_more" size={40} />{t.closeNowPlaying}</span>
          </button>
          <div className="mt">
            {p.album && <span className="t-cap">{t.npCap(p.album.title, p.album.year)}</span>}
            <Marquee className="song" title={v.title}>{v.title}</Marquee>
            <ArtistLinks className="art" name={v.artist} onOpen={p.onOpenArtist} />
            {v.codec && <span className="fmt tnum">{t.npFormat(v.codec, rate, v.bits)}</span>}
            <div className="acts">
              <button type="button" className="c-btn icon fav" aria-pressed={fav} aria-label={fav ? t.unfavorite : t.favorite} title={fav ? t.unfavorite : t.favorite} onClick={() => p.onFavorite(id, !fav)}><Icon name={fav ? "favorite_fill" : "favorite"} /></button>
              <button type="button" className="c-btn icon" aria-label={t.addToPlaylist} title={t.addToPlaylist} onClick={(e) => p.onAddToPlaylist(e, id, v.title)}><Icon name="playlist_add" /></button>
              {v.album_key && <IconButton icon="album" label={t.goToAlbum} onClick={() => p.onOpenAlbum(v.album_key!)} />}
              <button type="button" className="c-btn icon" aria-label={t.moreActions} title={t.moreActions} onClick={(e) => p.onTrackMenu(e, id, v.title)}><Icon name="more_horiz" /></button>
            </div>
          </div>
        </div>
        <div className="trn">
          <div className="sk2">
            <span className="tnum">{duration(v.pos_ms / 1000)}</span>
            <div
              className="bar"
              role="slider"
              aria-label={t.seek}
              aria-valuemin={0}
              aria-valuemax={Math.round(v.len_ms / 1000)}
              aria-valuenow={Math.round(v.pos_ms / 1000)}
              aria-valuetext={t.playPositionText(duration(v.pos_ms / 1000), duration(v.len_ms / 1000))}
              tabIndex={0}
              style={{ "--p": `${(ratio * 100).toFixed(2)}%` } as React.CSSProperties}
              onClick={seek}
              onKeyDown={seekKeys(v, (ms) => run(api.playerSeek(ms)))}
            >
              <i />
            </div>
            <span className="tnum">{duration(v.len_ms / 1000)}</span>
          </div>
          <div className="ct2">
            <span className="lt2" />
            <div className="mid" role="group" aria-label={t.playbackControls}>
              <IconButton icon="shuffle" label={t.shuffle} on={v.shuffle} onClick={() => run(api.playerSetShuffle(!v.shuffle))} />
              <IconButton icon="skip_previous" label={t.prevSong} onClick={() => run(api.playerPrev())} />
              <IconButton icon={v.playing ? "pause" : "play_arrow"} label={v.playing ? t.pause : t.play} onClick={() => run(api.playerToggle())} />
              <IconButton icon="skip_next" label={t.nextSong} onClick={() => run(api.playerNext())} />
              <IconButton icon={v.repeat === "one" ? "repeat_one" : "repeat"} label={t.repeatLabel[v.repeat]} on={v.repeat !== "off"} onClick={() => run(api.playerSetRepeat(nextRepeat[v.repeat]))} />
            </div>
            <div className="rt2">
              <IconButton icon="queue_music" label={t.upNext} on={queueOpen} onClick={() => setQueueOpen((o) => !o)} />
              <VolumeButton volume={v.volume ?? 1} onSet={(x) => run(api.playerSetVolume(x))} />
            </div>
          </div>
        </div>
      </div>
      {queueOpen && queue.view && <Queue q={queue.view} covers={p.covers} source={p.source} onChange={queue.set} onJump={(i) => run(api.playerQueueJump(i))} onAutoJump={(i) => run(api.playerAutoplayJump(i))} onOpenArtist={p.onOpenArtist} />}
    </div>
  );
}

function fmtKhz(r: number): string {
  const k = r / 1000;
  return Number.isInteger(k) ? String(k) : k.toFixed(1);
}

/** 再生待ち。曲が替わったら取り直す。 */
// 曲が変わったとき、シャッフルやリピートを切り替えたときに読み直す（シャッフルで次の曲の並びが変わる）。
function useQueue(id: string | null, shuffle: boolean, repeat: Repeat) {
  const [view, set] = useState<QueueView | null>(null);
  useEffect(() => {
    let alive = true;
    api.playerQueue().then((q) => alive && set(q), console.error);
    return () => {
      alive = false;
    };
  }, [id, shuffle, repeat]);
  return { view, set };
}

/** ジャケットの平均の色。画面の背景にうっすら敷く。 */
export function useTint(url: string | null | undefined): string | null {
  const [tint, setTint] = useState<string | null>(null);
  useEffect(() => {
    if (!url) {
      setTint(null);
      return;
    }
    const img = new Image();
    img.onload = () => {
      const c = document.createElement("canvas");
      c.width = c.height = 8;
      const g = c.getContext("2d");
      if (!g) return;
      g.drawImage(img, 0, 0, 8, 8);
      const d = g.getImageData(0, 0, 8, 8).data;
      let [r, gg, b] = [0, 0, 0];
      for (let i = 0; i < d.length; i += 4) [r, gg, b] = [r + d[i], gg + d[i + 1], b + d[i + 2]];
      const n = d.length / 4;
      setTint(`${Math.round(r / n)}, ${Math.round(gg / n)}, ${Math.round(b / n)}`);
    };
    img.src = url;
  }, [url]);
  return tint;
}

function Queue({ q, covers, source, onChange, onJump, onAutoJump, onOpenArtist }: { q: QueueView; covers: Record<string, string | null>; source: string | null; onChange: (q: QueueView) => void; onJump: (index: number) => void; onAutoJump: (index: number) => void; onOpenArtist: (name: string) => void }) {
  const cur = q.current ?? 0;
  const rest = q.items.map((it, i) => ({ it, i })).filter(({ i }) => i > cur);
  const next = rest.filter(({ it }) => it.next);
  const from = rest.filter(({ it }) => !it.next && !it.auto);
  // 自動再生で列に入った曲と、これから自動再生で流す曲。どちらも「自動再生」の下に並べる。
  const auto = rest.filter(({ it }) => !it.next && it.auto);
  const left = q.items.slice(cur);
  const minutes = minutesOf(left.reduce((s, x) => s + x.len_ms, 0));
  // 行の並べ替え：押したまま動かし、離した行の場所へ移す。
  const [listRef] = useDropTarget<HTMLDivElement>(
    (d) => d.kind === "queue",
    (d, at) => {
      const to = Number(at.closest<HTMLElement>("[data-qi]")?.dataset.qi ?? NaN);
      if (d.kind === "queue" && Number.isFinite(to) && to > cur && to !== d.index) void api.playerQueueMove(d.index, to).then(onChange, console.error);
    },
  );

  const dragged = useRef(false);
  const row = (it: QueueItem, i: number, now = false) => (
    <div
      key={`${i}:${it.id}`}
      className={now ? "qr2 now" : "qr2"}
      data-qi={i}
      // 押すとその曲へ移る。再生待ちの行は流すためにあるので、1 回で流す（Enter も同じ）。
      // 押したまま動かしたときは並べ替えになり、移らない。
      tabIndex={now ? undefined : 0}
      onClick={now ? undefined : (e) => !(e.target as Element).closest("button") && !dragged.current && onJump(i)}
      onKeyDown={now ? undefined : (e) => e.key === "Enter" && e.currentTarget === e.target && onJump(i)}
      onPointerDown={now ? undefined : (e) => {
        if ((e.target as Element).closest("button")) return;
        dragged.current = false;
        const x0 = e.clientX, y0 = e.clientY;
        const move = (m: PointerEvent) => { if (Math.hypot(m.clientX - x0, m.clientY - y0) > 4) dragged.current = true; };
        window.addEventListener("pointermove", move);
        window.addEventListener("pointerup", () => window.removeEventListener("pointermove", move), { once: true });
        startDrag(e, { kind: "queue", index: i, label: it.title, cover: covers[it.album_key] });
      }}
    >
      <i style={covers[it.album_key] ? { backgroundImage: `url(${covers[it.album_key]})` } : undefined}>{now && <Icon name="graphic_eq" />}</i>
      <span style={{ minWidth: 0 }}>
        <span className="t">{it.title}</span>
        <ArtistLinks className="a" name={it.artist} onOpen={onOpenArtist} />
      </span>
      <span className="d tnum">{duration(it.len_ms / 1000)}</span>
      {!now && (
        <span className="ops">
          <span className="grip" title={t.reorder} aria-hidden="true"><Icon name="drag_indicator" size={18} /></span>
          <button type="button" className="c-btn icon" aria-label={t.removeFromQueue} title={t.removeFromQueue} onClick={() => void api.playerQueueRemove(i).then(onChange, console.error)}>
            <Icon name="close" size={18} />
          </button>
        </span>
      )}
    </div>
  );

  return (
    <section className="qc2" aria-label={t.upNext}>
      <div className="qh2">
        <h2>{t.upNext}</h2>
        <span className="t-sub tnum">{t.queueSummary(count(left.length), count(minutes))}</span>
      </div>
      <div ref={listRef} className="ql2">
        {q.items[cur] && row(q.items[cur], cur, true)}
        {next.length > 0 && <div className="qs2">{t.playingNext}</div>}
        {next.map(({ it, i }) => row(it, i))}
        {from.length > 0 && source && <div className="qs2">{t.queueFrom(source)}</div>}
        {from.map(({ it, i }) => row(it, i))}
        {(auto.length > 0 || (q.autoplay?.length ?? 0) > 0) && <div className="qs2">{t.autoplay}</div>}
        {auto.map(({ it, i }) => row(it, i))}
        {q.autoplay?.map((it, k) => (
          <div key={`a:${it.id}`} className="qr2 auto" tabIndex={0} onClick={() => onAutoJump(k)} onKeyDown={(e) => e.key === "Enter" && onAutoJump(k)}>
            <i style={covers[it.album_key] ? { backgroundImage: `url(${covers[it.album_key]})` } : undefined} />
            <span style={{ minWidth: 0 }}>
              <span className="t">{it.title}</span>
              <ArtistLinks className="a" name={it.artist} onOpen={onOpenArtist} />
            </span>
            <span className="d tnum">{duration(it.len_ms / 1000)}</span>
          </div>
        ))}
      </div>
    </section>
  );
}
