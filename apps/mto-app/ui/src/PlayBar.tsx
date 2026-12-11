// 下の再生のバー（新しい構成）。上の境目の線が再生位置。左にジャケットと曲名、真ん中に操作、
// 右に時間と音量。一度も再生していないときは出さない。音量は触れたときだけスライダーを重ねる。
import { useState } from "react";
import { api, type PlayerView, type Repeat } from "./api";
import { duration } from "./format";
import { Icon, IconButton } from "./ui";
import { t } from "./text";
import { Marquee } from "./Marquee";

const nextRepeat: Record<Repeat, Repeat> = { off: "all", all: "one", one: "off" };
const SEEK_STEP_MS = 5000;

export function PlayBar({ view, cover, upsample, onChange, onOpen, onUpsampling }: { view: PlayerView | null; cover: string | null | undefined; upsample: number | null; onChange: (v: PlayerView) => void; onOpen: () => void; onUpsampling: () => void }) {
  if (!view || !view.id) return null;
  const run = (p: Promise<PlayerView | null>) => void p.then((v) => v && onChange(v)).catch(console.error);
  const len = Math.max(1, view.len_ms);
  const p = Math.min(1, view.pos_ms / len);
  const time = duration(view.pos_ms / 1000);
  const length = duration(view.len_ms / 1000);
  const seek = (e: React.MouseEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    run(api.playerSeek(Math.round(((e.clientX - r.left) / r.width) * view.len_ms)));
  };
  const volume = view.volume ?? 1;
  return (
    <section className="pb" aria-label={t.nowPlaying}>
      <div
        className="edge"
        role="slider"
        aria-label={t.seek}
        aria-valuemin={0}
        aria-valuemax={Math.round(view.len_ms / 1000)}
        aria-valuenow={Math.round(view.pos_ms / 1000)}
        aria-valuetext={t.playPositionText(time, length)}
        tabIndex={0}
        style={{ "--p": `${(p * 100).toFixed(2)}%` } as React.CSSProperties}
        onClick={seek}
        onKeyDown={seekKeys(view, (ms) => run(api.playerSeek(ms)))}
      />
      <button type="button" className="sg" aria-label={t.openNowPlaying} onClick={onOpen}>
        <i style={cover ? { backgroundImage: `url(${cover})` } : undefined} />
        <span className="tx">
          <Marquee className="t" title={view.title}>{view.title}</Marquee>
          <span className="a" title={view.artist}>{view.artist}</span>
        </span>
      </button>
      <span className="ops" role="group" aria-label={t.playbackControls}>
        <IconButton icon="shuffle" label={t.shuffle} on={view.shuffle} onClick={() => run(api.playerSetShuffle(!view.shuffle))} />
        <IconButton icon="skip_previous" label={t.prevSong} onClick={() => run(api.playerPrev())} />
        <IconButton icon={view.playing ? "pause" : "play_arrow"} label={view.playing ? t.pause : t.play} onClick={() => run(api.playerToggle())} />
        <IconButton icon="skip_next" label={t.nextSong} onClick={() => run(api.playerNext())} />
        <IconButton icon={view.repeat === "one" ? "repeat_one" : "repeat"} label={t.repeatLabel[view.repeat]} on={view.repeat !== "off"} onClick={() => run(api.playerSetRepeat(nextRepeat[view.repeat]))} />
      </span>
      <div className="rt3">
        <span className="clock tnum">{time} / {length}</span>
        <IconButton icon="high_quality" label={t.upsamplingState(upsample)} on={!!upsample} onClick={onUpsampling} />
        <VolumeButton volume={volume} onSet={(v) => run(api.playerSetVolume(v))} />
      </div>
    </section>
  );
}

/** 再生位置の線をキーボードで動かす。← → で 5 秒、Home / End で頭と終わり。 */
export function seekKeys(view: PlayerView, seekTo: (ms: number) => void) {
  return (e: React.KeyboardEvent) => {
    const step = { ArrowLeft: -SEEK_STEP_MS, ArrowDown: -SEEK_STEP_MS, ArrowRight: SEEK_STEP_MS, ArrowUp: SEEK_STEP_MS }[e.key];
    let ms: number | null = step !== undefined ? view.pos_ms + step : e.key === "Home" ? 0 : e.key === "End" ? view.len_ms - 1000 : null;
    if (ms === null) return;
    e.preventDefault();
    ms = Math.max(0, Math.min(view.len_ms, ms));
    seekTo(Math.round(ms));
  };
}

/** 音量のボタン。触れたときだけ縦のスライダーを上に重ねる。 */
export function VolumeButton({ volume, onSet }: { volume: number; onSet: (v: number) => void }) {
  const [open, setOpen] = useState(false);
  const pct = Math.round(volume * 100);
  return (
    <span className="vol" onMouseEnter={() => setOpen(true)} onMouseLeave={() => setOpen(false)}>
      {open && (
        <span className="vol-pop float">
          <input
            type="range"
            min={0}
            max={100}
            value={pct}
            aria-label={t.volume}
            style={{ "--v": `${pct}%` } as React.CSSProperties}
            onChange={(e) => onSet(Number(e.currentTarget.value) / 100)}
          />
        </span>
      )}
      <button type="button" className="c-btn icon" aria-label={t.volume} title={t.volume} onClick={() => setOpen((v) => !v)}>
        <Icon name={volume === 0 ? "volume_off" : "volume_up"} />
      </button>
    </span>
  );
}
