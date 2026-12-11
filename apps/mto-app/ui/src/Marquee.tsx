// 入りきらない長い名前を、ゆっくり左へ流して最後まで見せる。端で少し止まり、また頭へ戻る。
// 入りきるときは動かさない。動きを減らす設定のときは流さず、右の端をフェードさせるだけ。
import { useLayoutEffect, useRef, type ReactNode } from "react";

/** 1 秒あたりに流す幅（px）。 */
const SPEED = 40;

export function Marquee({ children, className, title }: { children: ReactNode; className?: string; title?: string }) {
  const box = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const el = box.current;
    const inner = el?.firstElementChild as HTMLElement | null;
    if (!el || !inner) return;
    const fit = () => {
      const fade = parseFloat(getComputedStyle(el).getPropertyValue("--mqf")) || 24;
      const over = inner.scrollWidth - el.clientWidth;
      const on = over > 1;
      el.classList.toggle("mq-on", on);
      if (!on) return;
      // 最後の文字がフェードの外まで来るよう、フェードの幅だけ多めに流す。
      const shift = over + fade;
      el.style.setProperty("--mq", `${-shift}px`);
      // 流す時間に、両端で止まる時間（全体の 4 割）を足す。
      el.style.setProperty("--mqt", `${(shift / SPEED / 0.6).toFixed(2)}s`);
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    ro.observe(inner);
    return () => ro.disconnect();
  }, [children]);
  return (
    <span ref={box} className={className ? `mq ${className}` : "mq"} title={title}>
      <span className="mq-in">{children}</span>
    </span>
  );
}
