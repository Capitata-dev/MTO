// サイドバーの一番下の再生の部品。曲名とアーティストを2行に、再生位置のバーの下に時間、その下に操作。
// 一度も再生していないときは出さない。音量のボタンは置かない（Windows の音量を使う）。
import { useEffect, useState } from "react";
import { api, type PlayerView, type Repeat } from "./api";
import { duration } from "./format";
import { IconButton } from "./ui";
import { t } from "./text";

const nextRepeat: Record<Repeat, Repeat> = { off: "all", all: "one", one: "off" };

export function usePlayer(): [PlayerView | null, (v: PlayerView | null) => void] {
  const [view, setView] = useState<PlayerView | null>(null);
  useEffect(() => {
    void api.playerState().then((v) => v && setView(v)).catch(() => {});
    const un = api.onPlayer(setView);
    return () => void un.then((f) => f());
  }, []);
  return [view, setView];
}

export function Player({ view, onChange }: { view: PlayerView | null; onChange: (v: PlayerView | null) => void }) {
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
  return (
    <section className="c-play" aria-label={t.nowPlaying}>
      <div className="song">
        <span>
          <span className="tt" title={view.title}>{view.title}</span>
          <span className="ar" title={view.artist}>{view.artist}</span>
        </span>
      </div>
      <div className="pos">
        <div
          className="c-prog seek"
          role="progressbar"
          aria-label={t.playPosition}
          aria-valuemin={0}
          aria-valuemax={Math.round(view.len_ms / 1000)}
          aria-valuenow={Math.round(view.pos_ms / 1000)}
          aria-valuetext={t.playPositionText(time, length)}
          style={{ "--p": `${(p * 100).toFixed(2)}%` } as React.CSSProperties}
          onClick={seek}
        />
        <span className="tm tnum"><span>{time}</span><span>{length}</span></span>
      </div>
      <span className="c-ops" role="group" aria-label={t.playbackControls}>
        <IconButton icon="shuffle" label={t.shuffle} on={view.shuffle} onClick={() => run(api.playerSetShuffle(!view.shuffle))} />
        <IconButton icon="skip_previous" label={t.prevSong} onClick={() => run(api.playerPrev())} />
        <IconButton icon={view.playing ? "pause" : "play_arrow"} label={view.playing ? t.pause : t.play} onClick={() => run(api.playerToggle())} />
        <IconButton icon="skip_next" label={t.nextSong} onClick={() => run(api.playerNext())} />
        <IconButton
          icon={view.repeat === "one" ? "repeat_one" : "repeat"}
          label={t.repeatLabel[view.repeat]}
          on={view.repeat !== "off"}
          onClick={() => run(api.playerSetRepeat(nextRepeat[view.repeat]))}
        />
      </span>
    </section>
  );
}
