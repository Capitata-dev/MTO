// スクロールする欄の端（デザインの「動きの方針」の板の 7）。アプリ全体で 1 か所だけで受け持つ。
// スクロールバーはどこにも出さない（styles.css）。かわりに、続きがある側の端だけを背景へフェードさせる：
// 上に戻れるときは上の端（ft）、下に続きがあるときは下の端（fb）。端まで来たら外す（120 ms）。
// 欄ごとに付け忘れないよう、スクロールする要素（overflow-y が auto か scroll）を自分で見つけて付ける。
// ダイアログの箱そのものは除く（箱の縁が消えて見えるため。中の欄には付く）。

// アルバムの左の欄（ジャケット・名前・再生ボタン）も除く。端のフェードが再生ボタンにかかるため。
const SKIP = ".c-dialog, .pg .hero";
const scrollers = new Set<HTMLElement>();

function isScroller(el: Element): boolean {
  if (!(el instanceof HTMLElement) || el.matches(SKIP)) return false;
  const o = getComputedStyle(el).overflowY;
  return o === "auto" || o === "scroll";
}

function update(el: HTMLElement) {
  if (!el.isConnected) {
    scrollers.delete(el);
    ro.unobserve(el);
    return;
  }
  el.classList.toggle("ft", el.scrollTop > 1);
  el.classList.toggle("fb", Math.ceil(el.scrollTop + el.clientHeight) < el.scrollHeight - 1);
}

const ro = new ResizeObserver((entries) => {
  for (const e of entries) update(e.target as HTMLElement);
});

function add(el: HTMLElement) {
  if (scrollers.has(el)) return;
  scrollers.add(el);
  el.classList.add("efade");
  ro.observe(el);
  update(el);
}

function scan(root: Element) {
  if (isScroller(root)) add(root as HTMLElement);
  const w = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);
  for (let n = w.nextNode(); n; n = w.nextNode()) if (isScroller(n as Element)) add(n as HTMLElement);
}

let queued: Element[] = [];
let frame = 0;
function flush() {
  frame = 0;
  const q = queued;
  queued = [];
  for (const el of q) if (el.isConnected) scan(el);
  // 中身が増えたり減ったりしたので、見つけてある欄をすべて見直す（読むだけなので軽い）。
  for (const el of scrollers) update(el);
}
function later(el?: Element) {
  if (el) queued.push(el);
  if (!frame) frame = requestAnimationFrame(flush);
}

/** 起動時に 1 回呼ぶ。 */
export function installEdgeFade() {
  scan(document.body);
  new MutationObserver((records) => {
    for (const r of records) {
      if (r.type === "attributes") {
        // class が変わった要素だけを見る（中身は見ない）。スクロールしなくなった欄からは外す。
        const el = r.target as HTMLElement;
        const now = isScroller(el);
        if (now && !scrollers.has(el)) add(el);
        else if (!now && scrollers.has(el)) {
          scrollers.delete(el);
          ro.unobserve(el);
          el.classList.remove("efade", "ft", "fb");
        }
      } else {
        for (const n of r.addedNodes) if (n instanceof Element) later(n);
        later();
      }
    }
  }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["class"] });
  document.addEventListener(
    "scroll",
    (e) => {
      const el = e.target;
      if (el instanceof HTMLElement && scrollers.has(el)) update(el);
    },
    { capture: true, passive: true },
  );
}
