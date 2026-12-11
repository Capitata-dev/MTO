// 動き（デザインの Motion のボード）。動きは「どこから来て、どこへ行ったか」を伝えるためだけに使う。
// 「控えめ」（設定、または Windows のアニメーション効果がオフ）のときは、位置の動きを止めて 120 ms のフェードだけにする。
// 値は MIT ライセンスの metro-dreamland を参考にしたもの。
import { useLayoutEffect, useRef, type RefObject } from "react";
import { reducedMotion } from "./prefs";

export const EASE_OUT = "cubic-bezier(0.1, 0.9, 0.2, 1)";
export const EASE_IN = "cubic-bezier(0.7, 0, 1, 0.5)";
export const EASE_IO = "cubic-bezier(0.45, 0, 0.15, 1)";
export const SPRING = "cubic-bezier(0.2, 0.9, 0.3, 1.3)";
const FADE_MS = 120;

function fadeIn(el: Element, delay = 0) {
  el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: FADE_MS, delay, easing: "linear", fill: "backwards" });
}

/** ジャケットの写しにする、飾りのないただの箱（枠・縁・押したときの見た目を持たない）。 */
function coverBox(el: HTMLElement): HTMLElement {
  const node = document.createElement("div");
  node.setAttribute("aria-hidden", "true");
  for (const c of Array.from(el.children)) node.appendChild(c.cloneNode(true));
  node.style.border = "0";
  node.style.outline = "none";
  node.style.boxSizing = "border-box";
  return node;
}

/** ジャケットを、アプリのいちばん上の層で from から el の場所まで飛ばす（back なら el の場所から from へ）。
 *  画面の中で動かすと、スクロールする欄の端のフェードや、はみ出しを切る枠、曲の一覧の箱に削られるため、
 *  動いている間は写しを body の直下に出し、本物は隠しておく。着いたら本物に戻す。 */
function flyOnTop(el: HTMLElement, from: DOMRect, ms: number, back = false): Animation {
  const to = el.getBoundingClientRect();
  const cs = getComputedStyle(el);
  // 写しはただの箱にする（ボタンを複製すると、ボタンの決まりの白い縁が付くため）。中身（2×2 の 4 枚など）だけ写す。
  const node = coverBox(el);
  Object.assign(node.style, {
    position: "fixed",
    left: `${to.left}px`,
    top: `${to.top}px`,
    width: `${to.width}px`,
    height: `${to.height}px`,
    margin: "0",
    zIndex: "60",
    pointerEvents: "none",
    backgroundImage: cs.backgroundImage,
    backgroundColor: cs.backgroundColor,
    backgroundSize: cs.backgroundSize,
    backgroundPosition: cs.backgroundPosition,
    backgroundRepeat: cs.backgroundRepeat,
    boxShadow: cs.boxShadow,
    display: cs.display,
    placeItems: cs.placeItems,
    padding: cs.padding,
    color: cs.color,
    fontSize: cs.fontSize,
    textAlign: cs.textAlign,
    overflow: "hidden",
    transform: "none",
    maskImage: "none",
    opacity: "1",
    gridTemplateColumns: cs.gridTemplateColumns,
    gridTemplateRows: cs.gridTemplateRows,
    gap: cs.gap,
  });
  // まとめの 2×2 は、中の 4 枚の見た目も写す（写しは元の場所の決まりから外れるため）。
  const src = el.children;
  [...node.children].forEach((c, i) => {
    const o = src[i];
    if (!(c instanceof HTMLElement) || !o) return;
    const oc = getComputedStyle(o);
    Object.assign(c.style, { display: oc.display, minHeight: "0", backgroundImage: oc.backgroundImage, backgroundColor: oc.backgroundColor, backgroundSize: oc.backgroundSize, backgroundPosition: oc.backgroundPosition, backgroundRepeat: oc.backgroundRepeat });
  });
  document.body.appendChild(node);
  const keep = el.style.visibility;
  el.style.visibility = "hidden";
  const a = flyRect(node, from, to, ms, back);
  const done = () => {
    el.style.visibility = keep;
    node.remove();
  };
  a.finished.then(done, done);
  return a;
}


/** 見えている範囲に入っているか（`box` は欄の範囲）。 */
function visibleIn(r: DOMRect, box: DOMRect) {
  return r.bottom > box.top && r.top < box.bottom && r.right > box.left && r.left < box.right;
}

/** 元の要素の、スクロールしている位置を写しに移す（写しは 0 から始まるため）。 */
function copyScroll(from: Element, to: Element) {
  to.scrollTop = from.scrollTop;
  to.scrollLeft = from.scrollLeft;
  const a = from.querySelectorAll("*");
  const b = to.querySelectorAll("*");
  a.forEach((x, i) => {
    if (x.scrollTop || x.scrollLeft) {
      b[i].scrollTop = x.scrollTop;
      b[i].scrollLeft = x.scrollLeft;
    }
  });
}

/** 要素の写しを、同じ位置に固定して置く。消える動きを見せるのに使う。 */
function ghost(el: HTMLElement, clip?: DOMRect): { node: HTMLElement; remove: () => void } {
  const r = el.getBoundingClientRect();
  const node = el.cloneNode(true) as HTMLElement;
  node.removeAttribute("id");
  node.setAttribute("aria-hidden", "true");
  node.style.position = "fixed";
  node.style.left = `${r.left - (clip?.left ?? 0)}px`;
  node.style.top = `${r.top - (clip?.top ?? 0)}px`;
  node.style.width = `${r.width}px`;
  node.style.height = `${r.height}px`;
  node.style.margin = "0";
  node.style.pointerEvents = "none";
  let holder: HTMLElement = node;
  if (clip) {
    // 欄の外にはみ出さないよう、欄の大きさの箱で切る。
    holder = document.createElement("div");
    Object.assign(holder.style, { position: "fixed", left: `${clip.left}px`, top: `${clip.top}px`, width: `${clip.width}px`, height: `${clip.height}px`, overflow: "hidden", pointerEvents: "none", zIndex: "5" });
    node.style.position = "absolute";
    holder.appendChild(node);
  }
  document.body.appendChild(holder);
  return { node, remove: () => holder.remove() };
}

// ---- 1 画面の切り替え（ターンスタイル）と 5 一覧の段差 ----

const TURN_OUT_MS = 260;
const TURN_IN_MS = 420;
let leaveEndsAt = 0;

/** 画面を移る直前に呼ぶ。今の中央の欄の写しを、左の辺を軸に回して消す。 */
export function pageLeave() {
  const main = pageRoot();
  if (!main || reducedMotion()) return;
  const box = main.getBoundingClientRect();
  const g = ghost(main, box);
  copyScroll(main, g.node);
  g.node.style.left = "0";
  g.node.style.top = "0";
  g.node.style.transformOrigin = "0 50%";
  const a = g.node.animate(
    [
      { transform: "perspective(1600px) rotateY(0deg)", opacity: 1 },
      { transform: "perspective(1600px) rotateY(-50deg)", opacity: 0 },
    ],
    { duration: TURN_OUT_MS, easing: EASE_IN, fill: "forwards" },
  );
  leaveEndsAt = performance.now() + TURN_OUT_MS;
  a.finished.then(g.remove, g.remove);
}

/** 新しい画面が出たあとに呼ぶ。前の画面が消え終わってから、回って入る。行は上から順に少し遅れて入る。 */
export function pageEnter(main: HTMLElement) {
  if (reducedMotion()) {
    fadeIn(main);
    return;
  }
  const delay = Math.max(0, leaveEndsAt - performance.now());
  main.style.transformOrigin = "0 50%";
  main.animate(
    [
      { transform: "perspective(1600px) rotateY(80deg)", opacity: 0 },
      { transform: "perspective(1600px) rotateY(0deg)", opacity: 1 },
    ],
    { duration: TURN_IN_MS, delay, easing: EASE_OUT, fill: "backwards" },
  );
  stagger(main, delay);
}

/** 見えている行を、上から 30 ms ずつ遅らせて右から入れる（最大 10 行）。 */
export function stagger(root: HTMLElement, delay = 0) {
  if (reducedMotion()) return;
  const box = root.getBoundingClientRect();
  const rows = [...root.querySelectorAll<HTMLElement>(".alb, .tr, .srow, .trow, .mix, .kv")].filter((r) => visibleIn(r.getBoundingClientRect(), box));
  rows.slice(0, 10).forEach((r, i) => {
    r.animate(
      [
        { transform: "translateX(40px)", opacity: 0 },
        { transform: "none", opacity: 1 },
      ],
      { duration: TURN_IN_MS, delay: delay + i * 30, easing: EASE_OUT, fill: "backwards" },
    );
  });
}

// ---- 2 アルバムを開く（コンティニュアム） ----
// ホームでは同じアルバムが何か所にも出るので、押したカード（何番目か）を覚えておき、戻るときもそこへ収める。

const CONT_MS = 460;
/** 動く物が着いたあとに、名前や操作を薄く出す長さ。文字は動きの途中では出さない（「動きの方針」の板）。 */
const SETTLE_MS = 120;
let cont: { rect: DOMRect; key: string; scroll: number; nth: number } | null = null;
let opened: { key: string; scroll: number; nth: number } | null = null;

/** スクロールの位置を戻す。中身があとから並ぶ（高さが足りない）ときは、届くまで数フレーム置き直す。 */
export function restoreScroll(el: HTMLElement, y: number) {
  let n = 0;
  const set = () => {
    el.scrollTop = y;
    if (Math.abs(el.scrollTop - y) > 1 && ++n < 40) requestAnimationFrame(set);
  };
  set();
}

/** 左の画面の外側（スクロールする所）。 */
export function pageRoot(): HTMLElement | null {
  return document.querySelector<HTMLElement>(".body > .paged, .body > main.main");
}
// カードの印：アルバムは data-album（アルバムの key）、まとめ・プレイリストは data-card（"mix:題名" や "playlist:id"）。
const cards = (key: string) => [...document.querySelectorAll<HTMLElement>(`.body [data-album="${CSS.escape(key)}"], .body [data-card="${CSS.escape(key)}"]`)];
/** カードの中の、動かすジャケット（アルバムは 1 枚、まとめは 2×2）。 */
const coverOf = (card: Element | undefined) => card?.querySelector<HTMLElement>(".cv, .mx4") ?? null;

/** 今の画面に、この印のカードがあるか（あればジャケットを動かして開ける）。 */
export const hasCard = (key: string) => cards(key).length > 0;

/** ジャケットを押してアルバムを開く直前に呼ぶ。 */
export function albumOpen(key: string) {
  const root = pageRoot();
  const scroll = root?.scrollTop ?? 0;
  const list = cards(key);
  const pressed = document.activeElement?.closest<HTMLElement>(`[data-album="${CSS.escape(key)}"], [data-card="${CSS.escape(key)}"]`);
  const nth = Math.max(0, pressed ? list.indexOf(pressed) : 0);
  const el = coverOf(list[nth]);
  opened = { key, scroll, nth };
  cont = el ? { rect: el.getBoundingClientRect(), key, scroll, nth } : null;
}

/** アルバムの画面からホームへ戻る直前に呼ぶ。 */
export function albumBack(key: string) {
  const el = document.querySelector<HTMLElement>(".body [data-cover]");
  const o = opened && opened.key === key ? opened : { key, scroll: 0, nth: 0 };
  cont = el ? { rect: el.getBoundingClientRect(), key, scroll: o.scroll, nth: o.nth } : null;
  if (!el) cont = null;
  backScroll = o.scroll;
}
let backScroll: number | null = null;

/** 開いた（戻った）あとに呼ぶ。押したジャケットが、そのまま新しい場所へ移る。ほかはあとから現れる。 */
export function albumArrive(root: HTMLElement, isOpen: boolean, tries = 0) {
  const from = cont;
  cont = null;
  const y = backScroll;
  if (!isOpen && y !== null && tries === 0) restoreScroll(root, y);
  backScroll = null;
  const target = isOpen
    ? root.querySelector<HTMLElement>("[data-cover]")
    : from && coverOf(cards(from.key)[from.nth] ?? cards(from.key)[0]);
  // 戻り先のカードがまだ並んでいない（一覧があとから描かれる）ときは、描かれるまで数フレーム待つ。
  // 待つ間は画面を隠しておき、文字が先に出ないようにする。
  // スクロールの位置がまだ戻りきっていない（下のほうのカード）ときも同じ。戻る前に測ると画面の外と見て、ただのフェードになる。
  const scrolling = !isOpen && y !== null && Math.abs(root.scrollTop - y) > 1;
  if (from && (!target || scrolling) && !reducedMotion() && tries < 30) {
    root.style.opacity = "0";
    requestAnimationFrame(() => {
      cont = from;
      backScroll = y;
      albumArrive(root, isOpen, tries + 1);
    });
    return;
  }
  root.style.opacity = "";
  const box = root.getBoundingClientRect();
  if (reducedMotion() || !from || !target || !visibleIn(target.getBoundingClientRect(), box)) {
    fadeIn(root);
    return;
  }
  flyOnTop(target, from.rect, CONT_MS);
  // 動くジャケットのほか（名前・操作・ほかのカード）は、ジャケットが着いてから薄く現れる。
  // 動くジャケットから画面の外側までたどり、途中のすべての兄弟（見出し・ほかのカード・名前・曲の一覧）を隠す。
  // 同じ区切りの見出し（「最近追加したアルバム」など）も漏らさない。
  const keep = isOpen ? target : target.closest<HTMLElement>("[data-album], [data-card]") ?? target;
  settleOthers(root, keep, CONT_MS);
  if (!isOpen) {
    // 戻ったジャケットの名前も、ジャケットが着いてから出す。
    for (const c of keep?.querySelectorAll<HTMLElement>(":scope > :not(.cv):not(.mx4)") ?? []) {
      c.animate([{ opacity: 0 }, { opacity: 1 }], { duration: SETTLE_MS, delay: CONT_MS, easing: "linear", fill: "backwards" });
    }
  }
}

/** 動く物（keep）のほかを、着く（ms たつ）まで隠し、着いてから薄く出す。動いている間にあとから入ってきた要素
 *  （読み込みの遅い曲の一覧など）も同じように隠す。 */
function settleOthers(root: HTMLElement, keep: HTMLElement | null, ms: number) {
  const start = performance.now();
  const hide = (el: HTMLElement) => {
    const left = Math.max(0, ms - (performance.now() - start));
    el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: SETTLE_MS, delay: left, easing: "linear", fill: "backwards" });
  };
  for (const p of keep ? othersOf(root, keep) : [...root.children].filter((c): c is HTMLElement => c instanceof HTMLElement)) hide(p);
  const mo = new MutationObserver((recs) => {
    for (const r of recs) for (const n of r.addedNodes) if (n instanceof HTMLElement && !(keep && (n.contains(keep) || keep.contains(n)))) hide(n);
  });
  mo.observe(root, { childList: true, subtree: true });
  window.setTimeout(() => mo.disconnect(), ms);
}

/** el から root までの途中にある、el の側でない要素（兄弟）をすべて。 */
function othersOf(root: HTMLElement, el: HTMLElement): HTMLElement[] {
  const out: HTMLElement[] = [];
  for (let n: HTMLElement | null = el; n && n !== root; n = n.parentElement) {
    const up: HTMLElement | null = n.parentElement;
    if (!up) break;
    for (const c of Array.from(up.children)) if (c !== n && c instanceof HTMLElement) out.push(c);
  }
  return out;
}

// ---- 11 下のバーから再生中へ（画面の移り方の板の 3） ----
// 再生中の画面は下のバーが上へ広がって出て、閉じると下のバーへ縮んで戻る。ジャケットはバーとの間を行き来する。

const NP_OPEN_MS = 460;
const NP_CLOSE_MS = 300;
let npFrom: { bar: DOMRect; cover: DOMRect | null } | null = null;
let npGhost: { node: HTMLElement; remove: () => void; cover: DOMRect | null } | null = null;

/** 要素 el を、from の位置と大きさから今の場所へ動かす（逆向きは back）。 */
function flyRect(el: HTMLElement, from: DOMRect, to: DOMRect, duration: number, back = false) {
  const t = `translate(${from.left - to.left}px, ${from.top - to.top}px) scale(${from.width / to.width}, ${from.height / to.height})`;
  const frames = [
    { transformOrigin: "0 0", transform: t },
    { transformOrigin: "0 0", transform: "none" },
  ];
  return el.animate(back ? frames.reverse() : frames, { duration, easing: EASE_IO, fill: back ? "forwards" : "none" });
}

/** 再生中の画面を開く直前に呼ぶ。下のバーとそのジャケットの位置を覚える。 */
export function playerOpen() {
  const bar = document.querySelector<HTMLElement>(".pb");
  const cv = document.querySelector<HTMLElement>(".pb .sg i");
  npFrom = bar ? { bar: bar.getBoundingClientRect(), cover: cv?.getBoundingClientRect() ?? null } : null;
}

/** 再生中の画面が出たあとに呼ぶ。バーの高さから上へ広がり、ジャケットはバーの左から真ん中へ移る。 */
export function playerArrive(root: HTMLElement) {
  const from = npFrom;
  npFrom = null;
  if (reducedMotion() || !from) {
    fadeIn(root);
    return;
  }
  const r = root.getBoundingClientRect();
  const top = Math.max(0, from.bar.top - r.top);
  const bottom = Math.max(0, r.bottom - from.bar.bottom);
  root.animate([{ clipPath: `inset(${top}px 0 ${bottom}px 0)` }, { clipPath: "inset(0 0 0 0)" }], { duration: NP_OPEN_MS, easing: EASE_IO });
  const cv = root.querySelector<HTMLElement>(".hro .cv");
  // ジャケットは、広がっていく画面の縁に削られないよう、いちばん上の層で飛ばす。
  if (cv && from.cover) flyOnTop(cv, from.cover, NP_OPEN_MS);
  // ジャケットのほか（曲名・操作・再生待ち）は、広がり終わってから出す。
  settleOthers(root, cv && from.cover ? cv : null, NP_OPEN_MS);
}

/** 再生中の画面を閉じる直前に呼ぶ。今の画面の写しを残しておく。 */
export function playerLeave() {
  const root = document.querySelector<HTMLElement>(".stg");
  if (!root || reducedMotion()) return;
  const cover = root.querySelector<HTMLElement>(".hro .cv")?.getBoundingClientRect() ?? null;
  const g = ghost(root);
  copyScroll(root, g.node);
  g.node.style.zIndex = "30";
  npGhost = { ...g, cover };
}

/** 閉じたあとに呼ぶ。写しが下のバーへ縮み、ジャケットはバーの左へ戻る。 */
export function playerBack() {
  const g = npGhost;
  npGhost = null;
  if (!g) return;
  const bar = document.querySelector<HTMLElement>(".pb");
  if (!bar) {
    g.remove();
    return;
  }
  const b = bar.getBoundingClientRect();
  const r = g.node.getBoundingClientRect();
  const top = Math.max(0, b.top - r.top);
  const bottom = Math.max(0, r.bottom - b.bottom);
  const a = g.node.animate(
    [
      { clipPath: "inset(0 0 0 0)", opacity: 1, offset: 0 },
      { opacity: 1, offset: 0.7 },
      { clipPath: `inset(${top}px 0 ${bottom}px 0)`, opacity: 0, offset: 1 },
    ],
    { duration: NP_CLOSE_MS, easing: EASE_IO, fill: "forwards" },
  );
  // ジャケットは、縮んでいく画面の写しの縁に削られないよう、写しから出していちばん上の層でバーへ飛ばす。
  const gcv = g.node.querySelector<HTMLElement>(".hro .cv");
  const bcv = bar.querySelector<HTMLElement>(".sg i");
  if (gcv && bcv && g.cover) {
    const on = coverBox(gcv);
    const cs = getComputedStyle(gcv);
    Object.assign(on.style, { position: "fixed", left: `${g.cover.left}px`, top: `${g.cover.top}px`, width: `${g.cover.width}px`, height: `${g.cover.height}px`, margin: "0", zIndex: "60", pointerEvents: "none", backgroundImage: cs.backgroundImage, backgroundColor: cs.backgroundColor, backgroundSize: cs.backgroundSize, backgroundPosition: cs.backgroundPosition, boxShadow: cs.boxShadow });
    gcv.style.visibility = "hidden";
    document.body.appendChild(on);
    const fa = flyRect(on, bcv.getBoundingClientRect(), g.cover, NP_CLOSE_MS, true);
    fa.finished.then(() => on.remove(), () => on.remove());
  }
  // 曲名・操作・再生待ちは、縮む画面の縁で途中から切れて見えないよう、縮み始める前に消す。
  if (gcv) for (const o of othersOf(g.node, gcv)) o.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 100, easing: "linear", fill: "forwards" });
  // バーの曲名や操作は、ジャケットがバーに着いてから出す。
  bar.animate([{ opacity: 0 }, { opacity: 1 }], { duration: SETTLE_MS, delay: NP_CLOSE_MS, easing: "linear", fill: "backwards" });
  a.finished.then(g.remove, g.remove);
}

/** 再生ボタンを押したとき。押したジャケットの写しが下のバーのジャケットへ飛んで収まり、どこで流れているかを見せる。
 *  画面は変えない（画面の移り方の板の 2：記号だけのボタンはその場で働く）。 */
export function flyToBar(from: HTMLElement | null) {
  if (!from || reducedMotion()) return;
  const start = from.getBoundingClientRect();
  const g = ghost(from);
  g.node.style.zIndex = "30";
  // バーがまだない（初めての再生）ときに備えて、描かれるのを待つ。
  let tries = 0;
  const go = () => {
    const bcv = document.querySelector<HTMLElement>(".pb .sg i");
    if (!bcv) {
      if (++tries < 20) requestAnimationFrame(go);
      else g.remove();
      return;
    }
    const to = bcv.getBoundingClientRect();
    const a = g.node.animate(
      [
        { transformOrigin: "0 0", transform: "none", opacity: 1, offset: 0 },
        { opacity: 1, offset: 0.8 },
        { transformOrigin: "0 0", transform: `translate(${to.left - start.left}px, ${to.top - start.top}px) scale(${to.width / start.width}, ${to.height / start.height})`, opacity: 0, offset: 1 },
      ],
      { duration: CONT_MS, easing: EASE_IO, fill: "forwards" },
    );
    // バーのジャケットは、写しが着いてから現れる。
    bcv.animate([{ opacity: 0, offset: 0 }, { opacity: 0, offset: 0.8 }, { opacity: 1, offset: 1 }], { duration: CONT_MS, easing: "linear" });
    a.finished.then(g.remove, g.remove);
  };
  requestAnimationFrame(go);
}

// ---- 3 ジャケットを押したときの傾き ----

/** 押した位置に向かって沈み、離すと少し弾んで戻る。ジャケットだけに使う。 */
export function tiltPress(el: HTMLElement, e: React.PointerEvent) {
  if (e.button !== 0 || reducedMotion()) return;
  const r = el.getBoundingClientRect();
  const px = Math.max(-1, Math.min(1, (e.clientX - (r.left + r.width / 2)) / (r.width / 2)));
  const py = Math.max(-1, Math.min(1, (e.clientY - (r.top + r.height / 2)) / (r.height / 2)));
  el.style.transition = "transform 90ms ease-out";
  el.style.transform = `perspective(600px) rotateY(${(px * 13).toFixed(2)}deg) rotateX(${(-py * 13).toFixed(2)}deg) translateZ(-15px)`;
  const up = () => {
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", up);
    el.style.transition = `transform 260ms ${SPRING}`;
    el.style.transform = "";
  };
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", up);
}

// ---- 4 ダイアログと通知（スイベル） ----

/**
 * 出るときは上の辺を軸に起き上がり、消えるときは逆向きに速く倒れる。
 * `panel` はダイアログの面（外側の暗い幕と分けるとき）。消える動きは写しで見せるので、どの閉じ方でも動く。
 */
export function useSwivel(ref: RefObject<HTMLElement | null>, panelSelector?: string) {
  const last = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    last.current = ref.current;
  });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const panel = (panelSelector ? el.querySelector<HTMLElement>(panelSelector) : el) ?? el;
    if (reducedMotion()) fadeIn(el);
    else {
      panel.animate(
        [
          { transformOrigin: "50% 0", transform: "perspective(1200px) rotateX(-88deg)", opacity: 0 },
          { transformOrigin: "50% 0", transform: "perspective(1200px) rotateX(0deg)", opacity: 1 },
        ],
        { duration: 380, easing: EASE_OUT },
      );
      if (panel !== el) fadeIn(el);
    }
    return () => {
      const cur = last.current ?? el;
      // 消える前の見た目を写しておく。開発時の二度呼び（StrictMode）では要素が残るので、そのときは何もしない。
      const r = cur.getBoundingClientRect();
      const copy = cur.cloneNode(true) as HTMLElement;
      queueMicrotask(() => {
        if (cur.isConnected) return;
        // 暗い幕ごとのダイアログは、幕のクラスで画面に固定される。通知などは同じ位置に固定する。
        const fixed = cur.classList.contains("c-backdrop");
        copy.setAttribute("aria-hidden", "true");
        copy.style.pointerEvents = "none";
        if (!fixed) Object.assign(copy.style, { position: "fixed", left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, margin: "0", zIndex: "40" });
        document.body.appendChild(copy);
        const remove = () => copy.remove();
        if (reducedMotion()) {
          copy.animate([{ opacity: 1 }, { opacity: 0 }], { duration: FADE_MS, fill: "forwards" }).finished.then(remove, remove);
          return;
        }
        const p = (panelSelector ? copy.querySelector<HTMLElement>(panelSelector) : copy) ?? copy;
        const a = p.animate(
          [
            { transformOrigin: "50% 0", transform: "perspective(1200px) rotateX(0deg)", opacity: 1 },
            { transformOrigin: "50% 0", transform: "perspective(1200px) rotateX(-88deg)", opacity: 0 },
          ],
          { duration: 200, easing: EASE_IN, fill: "forwards" },
        );
        if (p !== copy) copy.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 200, fill: "forwards" });
        a.finished.then(remove, remove);
      });
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
}

// ---- 7 数字の変化 ----

/** 値が変わったら、新しい数字を下から差し込む（180 ms）。数え上げはしない。 */
export function useRollIn(ref: RefObject<HTMLElement | null>, value: unknown) {
  const prev = useRef(value);
  useLayoutEffect(() => {
    if (prev.current === value) return;
    prev.current = value;
    const el = ref.current;
    if (!el || reducedMotion()) return;
    el.animate(
      [
        { translate: "0 0.5em", opacity: 0 },
        { translate: "0 0", opacity: 1 },
      ],
      { duration: 180, easing: EASE_OUT },
    );
  }, [value, ref]);
}

// ---- 9 一覧の並べ替え・絞り込み ----

type Pos = { x: number; y: number; w: number; h: number; el: HTMLElement };

/**
 * 並べ替え・絞り込みで、残るものは新しい場所へすべり、消えるものはその場で薄くなり、
 * 新しく入るものは動きが終わってから現れる。`trigger` が変わったときだけ動かす。
 * 子は `data-key` を持つこと。`container` は `position: relative` にしておく。
 */
export function useReorder(container: RefObject<HTMLElement | null>, trigger: unknown) {
  const before = useRef<Map<string, Pos>>(new Map());
  const prevTrigger = useRef(trigger);
  useLayoutEffect(() => {
    const box = container.current;
    if (!box) return;
    const now = new Map<string, Pos>();
    for (const el of box.querySelectorAll<HTMLElement>(":scope > [data-key]")) now.set(el.dataset.key!, { x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight, el });
    const old = before.current;
    before.current = now;
    if (prevTrigger.current === trigger) return;
    prevTrigger.current = trigger;
    if (old.size === 0) return;

    const scroller = box.closest<HTMLElement>("main") ?? box;
    const view = scroller.getBoundingClientRect();
    const origin = box.getBoundingClientRect();
    const seen = (p: Pos) => visibleIn(new DOMRect(origin.left + p.x, origin.top + p.y, p.w || 1, p.h || 1), view);
    const reduced = reducedMotion();

    // 消えるもの：前の場所に写しを置いて薄くする。
    for (const [k, p] of old) {
      if (now.has(k) || !seen(p)) continue;
      const copy = p.el.cloneNode(true) as HTMLElement;
      Object.assign(copy.style, { position: "absolute", left: `${p.x}px`, top: `${p.y}px`, width: `${p.w}px`, margin: "0", pointerEvents: "none" });
      copy.setAttribute("aria-hidden", "true");
      copy.removeAttribute("data-key");
      box.appendChild(copy);
      const remove = () => copy.remove();
      copy.animate([{ opacity: 1 }, { opacity: 0 }], { duration: FADE_MS, fill: "forwards" }).finished.then(remove, remove);
    }

    let i = 0;
    for (const [k, p] of now) {
      const o = old.get(k);
      if (!o) {
        // 新しく入るもの：動きのあとに現れる（控えめのときはすぐフェード）。
        if (seen(p)) p.el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: reduced ? FADE_MS : 200, delay: reduced ? 0 : 300, fill: "backwards" });
        continue;
      }
      if (o.x === p.x && o.y === p.y) continue;
      if (reduced) continue; // 位置はすぐ変える。
      if (!seen(p) && !seen(o)) continue;
      if (!seen(o)) {
        // 見えていなかった所から入るものは、フェードだけ。
        p.el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 200, delay: 300, fill: "backwards" });
        continue;
      }
      p.el.animate(
        [{ transform: `translate(${o.x - p.x}px, ${o.y - p.y}px)` }, { transform: "none" }],
        { duration: 300, delay: Math.min(120, i * 15), easing: EASE_OUT, fill: "backwards" },
      );
      i++;
    }
  });
}

// ---- 8 長い曲名 ----

/** 入りきらないときだけ、2.6 秒止まってから 40 px/秒でゆっくり流し、端でまた止まって戻る。 */
export function useMarquee(box: RefObject<HTMLElement | null>, text: string) {
  useLayoutEffect(() => {
    const el = box.current;
    const inner = el?.firstElementChild as HTMLElement | null;
    if (!el || !inner || reducedMotion()) return;
    const dist = inner.scrollWidth - el.clientWidth;
    if (dist <= 0) return;
    const pause = 2600;
    const move = (dist / 40) * 1000;
    const total = pause + move;
    const a = inner.animate(
      [
        { transform: "translateX(0)", offset: 0 },
        { transform: "translateX(0)", offset: pause / total },
        { transform: `translateX(${-dist}px)`, offset: 1 },
      ],
      { duration: total, easing: "linear", iterations: Infinity, direction: "alternate" },
    );
    return () => a.cancel();
  }, [box, text]);
}
