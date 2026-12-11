// 大きな題名（.ttl）の字の大きさを、実際に入るかを測って決める。アプリ全体で 1 か所だけで受け持つ。
// 大きい順に試し、ひと続きの言葉（「エイティシックス」など）が途中で折れず、3 行までに収まる大きさにする。
// 日本語は言葉の切れ目でだけ折り返す（styles.css の word-break: auto-phrase）。
// どの大きさでも入らない長い言葉は、いちばん小さい大きさで途中で折る。

const SIZES = ["", "m", "s", "xs"] as const;
const MAX_LINES = 3;
const seen = new WeakMap<HTMLElement, { w: number; text: string }>();

function fit(el: HTMLElement) {
  const w = el.clientWidth;
  const text = el.textContent ?? "";
  const last = seen.get(el);
  if (!w || (last && last.w === w && last.text === text)) return;
  seen.set(el, { w, text });
  el.style.overflowWrap = "normal";
  for (const s of SIZES) {
    el.classList.remove("m", "s", "xs");
    if (s) el.classList.add(s);
    const lh = parseFloat(getComputedStyle(el).lineHeight) || 1;
    const lines = Math.round(el.scrollHeight / lh);
    if (el.scrollWidth <= el.clientWidth + 1 && lines <= MAX_LINES) break;
  }
  el.style.overflowWrap = "";
}

const ro = new ResizeObserver((entries) => {
  for (const e of entries) fit(e.target as HTMLElement);
});

function scan(root: ParentNode) {
  for (const el of root.querySelectorAll<HTMLElement>(".ttl")) {
    if (!seen.has(el)) ro.observe(el);
    fit(el);
  }
}

/** 起動時に 1 回呼ぶ。 */
export function installTitleFit() {
  scan(document);
  let frame = 0;
  new MutationObserver(() => {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      scan(document);
    });
  }).observe(document.body, { childList: true, subtree: true, characterData: true });
  // 字が読み込まれると幅が変わるので、測り直す。
  void document.fonts?.ready.then(() => {
    for (const el of document.querySelectorAll<HTMLElement>(".ttl")) seen.delete(el), fit(el);
  });
}
