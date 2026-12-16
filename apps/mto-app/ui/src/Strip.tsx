import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { t } from "./text";
import { Icon } from "./ui";

/**
 * 横に並ぶ段（ホームのおすすめ・アルバム・プレイリスト、機器の欄のアルバム）。
 * 横にスクロールできる：タッチパッドの横の動き、Shift+ホイール、キーボードで選んだカード、端の矢印のボタン。
 * ふつうのホイール（縦）は画面のスクロールに使うので、ここでは横にしない。
 * スクロールバーは出さず、続きがある側の端だけをフェードさせる（edgefade.ts の横向き）。
 */
export function Strip({ className, children }: { className: string; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const [edge, setEdge] = useState({ l: false, r: false });
  const update = useCallback(() => {
    const el = ref.current;
    if (!el) return;
    const l = el.scrollLeft > 1;
    const r = Math.ceil(el.scrollLeft + el.clientWidth) < el.scrollWidth - 1;
    setEdge((e) => (e.l === l && e.r === r ? e : { l, r }));
  }, []);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    const mo = new MutationObserver(update);
    mo.observe(el, { childList: true });
    el.addEventListener("scroll", update, { passive: true });
    return () => {
      ro.disconnect();
      mo.disconnect();
      el.removeEventListener("scroll", update);
    };
  }, [update]);
  // 見えている幅から 1 枚分を残して送る（続きのつながりが分かるように）。
  const go = (dir: number) => {
    const el = ref.current;
    if (!el) return;
    const card = (el.firstElementChild as HTMLElement | null)?.offsetWidth ?? 148;
    const reduced = document.documentElement.dataset.motion === "reduced";
    el.scrollBy({ left: dir * Math.max(card, el.clientWidth - card - 24), behavior: reduced ? "auto" : "smooth" });
  };
  return (
    <div className={`stripw${edge.l ? " fl" : ""}${edge.r ? " fr" : ""}`}>
      <div ref={ref} className={className}>
        {children}
      </div>
      {edge.l && (
        <button type="button" className="sarr l" tabIndex={-1} aria-label={t.scrollBack} title={t.scrollBack} onClick={() => go(-1)}>
          <Icon name="chevron_right" />
        </button>
      )}
      {edge.r && (
        <button type="button" className="sarr r" tabIndex={-1} aria-label={t.scrollMore} title={t.scrollMore} onClick={() => go(1)}>
          <Icon name="chevron_right" />
        </button>
      )}
    </div>
  );
}
