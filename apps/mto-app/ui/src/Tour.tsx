// 初回ツアー。初めて起動したときだけ、説明する場所のそばに1枚ずつ出す。
// 形は通知と同じポップアップ（アイコンは見出しの行だけ、本文とボタンは左端から）。右上の × でいつでも終えられる。
// 設定の「このアプリについて」から見直せる。見終えたかどうかは、この PC のこのアプリの保存領域に覚える。
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Button, Icon, IconButton, type IconName } from "./ui";
import { t } from "./text";

const DONE_KEY = "mto.tourDone";
export const tourDone = () => localStorage.getItem(DONE_KEY) === "1";

interface Step {
  icon: IconName;
  title: string;
  body: ReactNode;
  /** そばに出す場所（前から順に探し、見つかったものを使う）。 */
  near: string[];
}

function steps(): Step[] {
  return [
    { icon: "library_music", title: t.tourLibrary, body: <span className="t-body dim">{t.tourLibraryBody}</span>, near: ['[data-tour="library"]'] },
    {
      icon: "album",
      title: t.tourMarks,
      body: (
        <div className="marks t-body dim">
          <span><Icon name="check" size={16} />{t.filterSynced}</span>
          <span><Icon name="add" size={16} />{t.filterAdding}</span>
          <span><span style={{ width: 16, flexShrink: 0 }} />{t.tourMarksNone}</span>
        </div>
      ),
      near: [".albums .album", '[data-tour="library"]'],
    },
    {
      icon: "devices",
      title: t.tourDevices,
      body: (
        <div className="v16" style={{ gap: 12 }}>
          <span className="t-body dim">{t.tourDevicesBody}</span>
          <span className="kinds t-sub">
            <span><Icon name="smartphone" size={16} />{t.tourKindPhone}</span>
            <span><Icon name="headphones" size={16} />DAP</span>
            <span><Icon name="sd_card" size={16} />{t.tourKindSd}</span>
          </span>
        </div>
      ),
      near: ['[data-tour="devices"]'],
    },
    { icon: "sync", title: t.tourSync, body: <span className="t-body dim">{t.tourSyncBody}</span>, near: ["aside.panel", '[data-tour="devices"]'] },
    { icon: "eject", title: t.tourEject, body: <span className="t-body dim">{t.tourEjectBody}</span>, near: ['[data-tour="devices"]'] },
    {
      icon: "input",
      title: t.tourCd,
      body: (
        <>
          <span className="t-body dim">{t.tourCdBody}</span>
          <span className="t-sub">{t.tourAgain}</span>
        </>
      ),
      near: ['[data-tour="cd"]', '[data-tour="library"]'],
    },
  ];
}

const W = 368;
const GAP = 16;

export function Tour({ onClose }: { onClose: () => void }) {
  const list = steps();
  const [i, setI] = useState(0);
  const ref = useRef<HTMLElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const step = list[i];

  // 説明する場所の右（右に場所がなければ左）に出す。画面からはみ出さないよう上下を詰める。
  useLayoutEffect(() => {
    const place = () => {
      const el = step.near.map((s) => document.querySelector<HTMLElement>(s)).find(Boolean);
      const h = ref.current?.offsetHeight ?? 200;
      if (!el) {
        setPos({ left: Math.round((window.innerWidth - W) / 2), top: Math.round((window.innerHeight - h) / 2) });
        return;
      }
      const r = el.getBoundingClientRect();
      const right = r.right + GAP + W <= window.innerWidth - GAP;
      const left = right ? r.right + GAP : Math.max(GAP, r.left - GAP - W);
      const top = Math.max(GAP, Math.min(r.top, window.innerHeight - h - GAP));
      setPos({ left: Math.round(left), top: Math.round(top) });
    };
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [i]); // eslint-disable-line react-hooks/exhaustive-deps

  const finish = () => {
    localStorage.setItem(DONE_KEY, "1");
    onClose();
  };
  const last = i === list.length - 1;

  return (
    <section
      ref={ref}
      className="c-pop tour"
      aria-label={t.tourStep(i + 1, list.length)}
      style={pos ? { left: pos.left, top: pos.top } : { visibility: "hidden" }}
      onKeyDown={(e) => e.key === "Escape" && finish()}
    >
      <div className="hd">
        <Icon name={step.icon} size={24} />
        <span className="t-head">{step.title}</span>
      </div>
      {step.body}
      <div className="acts">
        <span className="step">{i + 1} / {list.length}</span>
        <Button kind="primary" className="w1" onClick={() => (last ? finish() : setI(i + 1))}>{last ? t.tourStart : t.tourNext}</Button>
      </div>
      <span className="x"><IconButton icon="close" label={t.tourEnd} onClick={finish} /></span>
    </section>
  );
}
