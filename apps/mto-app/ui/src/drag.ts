// アプリの中のドラッグ。OS のドラッグ（HTML5）は WebView では受け手が決まらず「禁止」のカーソルになるため、
// ポインターの動きだけで作る。押して 6 px 動かすと始まり、離した所の受け手に渡す。Esc で取りやめる。
import { useCallback, useRef, useState } from "react";

export type DragItem =
  | { kind: "album"; key: string; label: string; cover?: string | null }
  | { kind: "song"; id: string; label: string; cover?: string | null }
  | { kind: "queue"; index: number; label: string; cover?: string | null };

type Target = {
  accept: (d: DragItem) => boolean;
  /** `at` は離した位置にある要素（受け手の中のどの行かを知るのに使う）。 */
  drop: (d: DragItem, at: Element) => void;
  setOver: (v: boolean) => void;
};

const targets = new Map<Element, Target>();
const THRESHOLD = 6;

function makeGhost(d: DragItem) {
  const g = document.createElement("div");
  g.className = "dghost";
  g.setAttribute("aria-hidden", "true");
  const i = document.createElement("i");
  if (d.cover) i.style.backgroundImage = `url(${d.cover})`;
  const s = document.createElement("span");
  s.textContent = d.label;
  g.append(i, s);
  document.body.append(g);
  return g;
}

/** 押したときに呼ぶ。動かさずに離せば、ふつうのクリックのまま。 */
export function startDrag(e: React.PointerEvent, item: DragItem) {
  if (e.button !== 0) return;
  const x0 = e.clientX;
  const y0 = e.clientY;
  let ghost: HTMLElement | null = null;
  let over: Target | null = null;

  const find = (x: number, y: number): [Target, Element] | null => {
    const hit = document.elementFromPoint(x, y);
    for (let el: Element | null = hit; el; el = el.parentElement) {
      const t = targets.get(el);
      if (t) return t.accept(item) ? [t, hit!] : null;
    }
    return null;
  };
  const setOver = (t: Target | null) => {
    if (t === over) return;
    over?.setOver(false);
    over = t;
    t?.setOver(true);
    ghost?.classList.toggle("ok", !!t);
  };

  const move = (ev: PointerEvent) => {
    if (!ghost) {
      if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < THRESHOLD) return;
      ghost = makeGhost(item);
      document.body.classList.add("dragging");
      window.getSelection()?.removeAllRanges();
    }
    ghost.style.transform = `translate(${ev.clientX + 14}px, ${ev.clientY + 14}px)`;
    setOver(find(ev.clientX, ev.clientY)?.[0] ?? null);
  };
  const end = (ev: PointerEvent | null) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", cancel);
    window.removeEventListener("keydown", key, true);
    if (!ghost) return;
    ghost.remove();
    ghost = null;
    document.body.classList.remove("dragging");
    setOver(null);
    // ドラッグのあとに来るクリック（アルバムを開くなど）は捨てる。
    const stop = (c: MouseEvent) => {
      c.stopPropagation();
      c.preventDefault();
    };
    window.addEventListener("click", stop, { capture: true, once: true });
    window.setTimeout(() => window.removeEventListener("click", stop, true), 0);
    const hit = ev && find(ev.clientX, ev.clientY);
    if (hit) hit[0].drop(item, hit[1]);
  };
  const up = (ev: PointerEvent) => end(ev);
  const cancel = () => end(null);
  const key = (ev: KeyboardEvent) => {
    if (ev.key !== "Escape" || !ghost) return;
    ev.preventDefault();
    ev.stopPropagation();
    end(null);
  };

  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", cancel);
  window.addEventListener("keydown", key, true);
}

/** 受け手にする要素の ref と、今その上にあるか。 */
export function useDropTarget<T extends HTMLElement>(accept: (d: DragItem) => boolean, drop: (d: DragItem, at: Element) => void) {
  const [over, setOver] = useState(false);
  const cb = useRef({ accept, drop });
  cb.current = { accept, drop };
  const el = useRef<T | null>(null);
  const target = useRef<Target>({ accept: (d) => cb.current.accept(d), drop: (d, at) => cb.current.drop(d, at), setOver });
  const ref = useCallback((node: T | null) => {
    if (el.current) targets.delete(el.current);
    el.current = node;
    if (node) targets.set(node, target.current);
  }, []);
  return [ref, over] as const;
}
