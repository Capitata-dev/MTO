// 押せる部品の点検。画面ごとに、押せるものを全部拾い、次を測る。
// - 押せる範囲の大きさ（幅・高さ）と、見た目（中身）の大きさ
// - となりの押せるものとの間隔（重なり）
// - カーソル（押せるのに矢印のまま、押せないのに指）
// - キーボードで届くか（Tab で止まるか）、読み上げの名前があるか
// 結果は target/e2e/audit/<画面>.json と、枠を描いた <画面>.png。
//
// 押せるものの見つけ方：button / a / input / select / [role=button…] に加え、
// React が要素に持たせている onClick・onDoubleClick・onPointerDown（__reactProps$…）も見る。
import fs from "node:fs";
import path from "node:path";
import { js } from "./jslit.mjs";

export const OUT = (root) => path.join(root, "audit");

// 画面の中で動かす。結果を返し、枠を描く（window.__auditClear() で消す）。
export const PROBE = String.raw`(() => {
  const propsOf = (el) => { const k = Object.keys(el).find((k) => k.startsWith("__reactProps$")); return k ? el[k] : null; };
  const vis = (el) => { const r = el.getBoundingClientRect(); const cs = getComputedStyle(el); return r.width > 0 && r.height > 0 && cs.visibility !== "hidden" && cs.display !== "none" && +cs.opacity !== 0 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth; };
  const NATIVE = "button, a[href], input:not([type=hidden]), select, textarea, summary, [role=button], [role=menuitem], [role=option], [role=tab], [role=checkbox], [role=switch], [role=slider], [role=link]";
  const all = [...document.querySelectorAll("body *")];
  const items = [];
  for (const el of all) {
    if (!vis(el)) continue;
    const p = propsOf(el);
    const handlers = p ? ["onClick", "onDoubleClick", "onPointerDown", "onMouseDown"].filter((h) => typeof p[h] === "function") : [];
    const native = el.matches(NATIVE);
    if (!native && !handlers.length) continue;
    // 画面の半分より大きいもの（ダイアログの外側の暗い部分など）は部品ではない。
    const rr = el.getBoundingClientRect();
    if (rr.width * rr.height > innerWidth * innerHeight * 0.5) continue;
    // ほかのもの（再生バー・ダイアログ）の下に隠れていて、マウスが届かないものは数えない。
    const cx = Math.min(innerWidth - 1, Math.max(0, rr.x + rr.width / 2)), cy = Math.min(innerHeight - 1, Math.max(0, rr.y + rr.height / 2));
    const hit = document.elementFromPoint(cx, cy);
    if (!hit || !(el === hit || el.contains(hit) || hit.contains(el))) continue;
    // 押せるものの中の押せるもの（行の中のボタン）は両方残す。押せるものに包まれた飾りは除く。
    items.push({ el, native, handlers });
  }
  // ドラッグだけ（onPointerDown だけ）で、押しても何も起きない要素は「ドラッグ元」として別にする。
  const name = (el) => (el.getAttribute("aria-label") || el.getAttribute("title") || el.innerText || el.value || "").trim().replace(/\s+/g, " ").slice(0, 40);
  const path = (el) => { const s = []; for (let e = el; e && e !== document.body && s.length < 4; e = e.parentElement) s.unshift(e.tagName.toLowerCase() + (e.className && typeof e.className === "string" ? "." + e.className.trim().split(/\s+/).slice(0, 2).join(".") : "")); return s.join(" > "); };
  const content = (el) => {
    // 見た目の大きさ：中の文字・アイコン・画像の外接矩形（背景や枠があれば要素そのもの）。
    const cs = getComputedStyle(el);
    const painted = cs.backgroundColor !== "rgba(0, 0, 0, 0)" || cs.backgroundImage !== "none" || parseFloat(cs.borderTopWidth) > 0 || cs.boxShadow !== "none";
    if (painted) return el.getBoundingClientRect();
    const range = document.createRange(); range.selectNodeContents(el);
    const r = range.getBoundingClientRect();
    return r.width && r.height ? r : el.getBoundingClientRect();
  };
  const out = items.map(({ el, native, handlers }, i) => {
    const r = el.getBoundingClientRect();
    const c = content(el);
    const cs = getComputedStyle(el);
    const clickable = native || handlers.some((h) => h !== "onPointerDown");
    const focusable = el.tabIndex >= 0 && !el.disabled;
    return {
      i, name: name(el), path: path(el), tag: el.tagName.toLowerCase(), role: el.getAttribute("role"), native,
      kind: clickable ? "click" : "drag", handlers, disabled: !!el.disabled || el.getAttribute("aria-disabled") === "true",
      x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height),
      cw: Math.round(c.width), ch: Math.round(c.height),
      cursor: cs.cursor, focusable, innerFocusable: !!el.querySelector("button:not([disabled]), a[href], [tabindex]:not([tabindex=\"-1\"])"), label: !!(el.getAttribute("aria-label") || el.innerText.trim() || el.getAttribute("title")),
    };
  });
  // となりとの間隔（同じ行・列で近いもの）。包む・包まれる関係は除く。
  for (const a of out) {
    let gap = Infinity, near = null;
    for (const b of out) {
      if (a === b || a.kind !== "click" || b.kind !== "click") continue;
      const ea = items[a.i].el, eb = items[b.i].el;
      if (ea.contains(eb) || eb.contains(ea)) continue;
      // 開いたメニューは下のものの上に重なるのが当たり前なので、比べない。
      const menu = ".c-menu, [role=menu], [role=listbox]";
      if (!!ea.closest(menu) !== !!eb.closest(menu)) continue;
      // 横・縦の重なりの長さ（正なら重なる、負なら離れている）。
      const ix = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
      const iy = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
      let d;
      if (ix > 0 && iy > 0) d = -1;
      else if (ix > 0) d = -iy; // 上下に並ぶ
      else if (iy > 0) d = -ix; // 左右に並ぶ
      else continue;
      if (d < gap) { gap = d; near = b.name || b.path; }
    }
    a.gap = gap === Infinity ? null : gap; a.near = near;
  }
  // 問題の判定。
  for (const a of out) {
    const p = [];
    const small = Math.min(a.w, a.h);
    // 細い線（再生位置）は、下のバーで 12 px・再生中の画面で 24 px を下限にする（「操作の決まり」の板）。
    const thin = a.role === "slider" && a.w >= 200;
    if (a.kind === "click" && !a.disabled && small < (thin ? 12 : 24)) p.push("小さすぎる(<" + (thin ? 12 : 24) + ")");
    else if (a.kind === "click" && !a.disabled && !thin && small < 32) p.push("小さめ(<32)");
    if (a.kind === "click" && a.gap === -1) p.push("重なる:" + a.near);
    // すき間なく並ぶ一覧・メニュー・切り替えは区切りがはっきりしているのでよい。気にするのは、小さい部品どうしが 1〜3 px で並ぶとき。
    else if (a.kind === "click" && a.gap !== null && a.gap > 0 && a.gap < 4 && small < 32) p.push("近すぎる(" + a.gap + "px):" + a.near);
    // ダブルクリックで再生する行は、Windows の一覧と同じく矢印のままでよい（「操作の決まり」の板）。
    const rowLike = a.handlers.includes("onDoubleClick") && !a.handlers.includes("onClick") && !a.native;
    if (a.kind === "click" && !a.disabled && !rowLike && a.cursor !== "pointer" && !["input", "textarea", "select"].includes(a.tag) && a.role !== "slider") p.push("カーソルが指でない(" + a.cursor + ")");
    // 中に Tab で届くボタンがあり、それで同じことができるもの（機器の欄のカード）はよい。
    if (a.kind === "click" && !a.focusable && !a.disabled && !a.innerFocusable) p.push("Tab で届かない");
    if (a.kind === "click" && !a.label) p.push("名前がない");
    a.problems = p;
    // 気づき（問題とは限らない）：見た目より押せる範囲がずっと広い。行全体を押せる作りなど。
    a.notes = a.kind === "click" && a.w * a.h > 0 && a.cw * a.ch > 0 && (a.cw * a.ch) / (a.w * a.h) < 0.25 ? ["見た目より範囲が広い"] : [];
  }
  // 押せないのに指のカーソル。
  const fake = [];
  for (const el of all) {
    if (!vis(el) || getComputedStyle(el).cursor !== "pointer") continue;
    if (items.some((it) => it.el === el || it.el.contains(el))) continue;
    // 指のカーソルを受け継いでいるだけの子（押せる親を持つ）は除く。
    if (el.parentElement && getComputedStyle(el.parentElement).cursor === "pointer") continue;
    const rr = el.getBoundingClientRect();
    const hit = document.elementFromPoint(Math.min(innerWidth - 1, rr.x + rr.width / 2), Math.min(innerHeight - 1, rr.y + rr.height / 2));
    if (!hit || !(el === hit || el.contains(hit))) continue;
    if (el.closest("label")) continue;
    const r = el.getBoundingClientRect();
    fake.push({ name: name(el), path: path(el), x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height), problems: ["押せないのに指のカーソル"] });
  }
  // 枠を描く。
  window.__auditClear?.();
  const layer = document.createElement("div");
  layer.style.cssText = "position:fixed;inset:0;pointer-events:none;z-index:99999";
  const box = (a, color, n) => {
    const d = document.createElement("div");
    d.style.cssText = "position:absolute;left:" + a.x + "px;top:" + a.y + "px;width:" + a.w + "px;height:" + a.h + "px;outline:1.5px solid " + color + ";background:" + color.replace(")", ",0.10)").replace("rgb", "rgba");
    if (n !== undefined) { const t = document.createElement("span"); t.textContent = n; t.style.cssText = "position:absolute;left:0;top:-13px;font:10px/12px monospace;color:#000;background:" + color + ";padding:0 2px"; d.append(t); }
    layer.append(d);
  };
  for (const a of out) box(a, a.problems.length ? "rgb(255,80,80)" : a.kind === "drag" ? "rgb(255,200,0)" : "rgb(80,220,120)", a.problems.length ? a.i : undefined);
  for (const f of fake) box(f, "rgb(200,120,255)");
  document.body.append(layer);
  window.__auditClear = () => { layer.remove(); window.__auditClear = null; };
  return { url: location.href, size: [innerWidth, innerHeight], items: out, fake };
})()`;

/** 今の画面を点検して、JSON と枠つきの画像を残す。問題の数を返す。 */
export async function audit(t, screen) {
  const dir = OUT(t.ROOT);
  fs.mkdirSync(dir, { recursive: true });
  // 枠を描く前の、そのままの画面（見た目の確認用）。
  await t.screenshot(path.join(dir, `${screen}-clean.png`));
  const r = await t.evaluate(PROBE);
  await t.sleep(50);
  await t.screenshot(path.join(dir, `${screen}.png`));
  await t.evaluate("window.__auditClear?.(), true");
  fs.writeFileSync(path.join(dir, `${screen}.json`), JSON.stringify(r, null, 1));
  // 画面に出ている文字（表記の点検 wording.mjs が使う）。見えている文字のかたまりと、読み上げ・ツールチップ・入力欄の説明。
  const texts = await t.evaluate(String.raw`(() => {
    const out = new Set();
    const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = w.nextNode(); n; n = w.nextNode()) {
      const el = n.parentElement;
      if (!el || !n.data.trim()) continue;
      const r = el.getBoundingClientRect(), cs = getComputedStyle(el);
      if (!r.width || !r.height || cs.visibility === "hidden" || cs.display === "none") continue;
      out.add(el.innerText?.trim() && el.children.length === 0 ? el.innerText.trim() : n.data.trim());
    }
    for (const el of document.querySelectorAll("[aria-label], [title], [placeholder]")) for (const a of ["aria-label", "title", "placeholder"]) { const v = el.getAttribute(a); if (v) out.add(v.trim()); }
    return [...out].filter((s) => /[ぁ-んァ-ン一-龠]/.test(s));
  })()`);
  fs.writeFileSync(path.join(dir, `${screen}-text.json`), JSON.stringify(texts, null, 1));
  const bad = r.items.filter((a) => a.problems.length).length + r.fake.length;
  console.log(`  ${screen}: 押せるもの ${r.items.length}（ドラッグ元 ${r.items.filter((a) => a.kind === "drag").length}）、問題 ${bad}`);
  return r;
}

/** 全画面の結果を、問題ごとにまとめた表にする（target/e2e/audit/summary.md）。 */
export function summarize(root) {
  const dir = OUT(root);
  const rows = [];
  for (const f of fs.readdirSync(dir).filter((f) => f.endsWith(".json") && !/-(tab|hover|text)\.json$/.test(f))) {
    const r = JSON.parse(fs.readFileSync(path.join(dir, f), "utf8"));
    const screen = f.replace(/\.json$/, "");
    for (const a of [...r.items, ...r.fake]) for (const p of a.problems ?? []) rows.push({ screen, p: p.split(":")[0].replace(/\(.*\)/, ""), detail: p, name: a.name, path: a.path, size: `${a.w}×${a.h}` });
  }
  const by = {};
  for (const r of rows) (by[r.p] ??= []).push(r);
  let md = "# 押せる部品の点検\n\n";
  for (const [p, list] of Object.entries(by).sort((a, b) => b[1].length - a[1].length)) {
    md += `## ${p}（${list.length}）\n\n| 画面 | 名前 | 大きさ | 詳しく | 場所 |\n|---|---|---|---|---|\n`;
    for (const r of list) md += `| ${r.screen} | ${r.name.replace(/\|/g, "/")} | ${r.size} | ${r.detail.replace(/\|/g, "/")} | \`${r.path}\` |\n`;
    md += "\n";
  }
  fs.writeFileSync(path.join(dir, "summary.md"), md);
  return path.join(dir, "summary.md");
}

/**
 * Tab キーで順にたどる。止まった要素と、フォーカスの印が見えるか（枠線・影・背景が、フォーカスのないときと違うか）を記録する。
 * 同じ要素に戻ったら（一周したら）やめる。結果は <画面>-tab.json と、順番を描いた <画面>-tab.png。
 */
export async function tabWalk(t, screen, max = 60) {
  const dir = OUT(t.ROOT);
  // ページの先頭から数える（直前に触った所から続けない）。
  await t.evaluate(`(document.activeElement?.blur(), document.body.tabIndex = -1, document.body.focus(), document.body.removeAttribute("tabindex"), window.__tabSeen = [], true)`);
  const steps = [];
  for (let i = 0; i < max; i++) {
    await t.press("Tab");
    await t.sleep(60);
    const s = await t.evaluate(String.raw`(() => {
      const el = document.activeElement;
      if (!el || el === document.body) return null;
      const name = (el.getAttribute("aria-label") || el.innerText || el.value || el.tagName).trim().replace(/\s+/g, " ").slice(0, 30);
      // 本体だけでなく、親（入力欄の下の線など）と中身（カードのジャケットの枠など）の変化も印とみなす。
      const one = (cs) => [cs.outlineStyle !== "none" && parseFloat(cs.outlineWidth) > 0 ? cs.outlineColor + " " + cs.outlineWidth : "", cs.boxShadow, cs.backgroundColor, cs.backgroundImage.slice(0, 80), cs.backgroundSize, cs.color, cs.borderColor].join("|");
      const pick = () => [el, el.parentElement, ...[...el.children].slice(0, 3)].filter(Boolean).map((e) => one(getComputedStyle(e))).join("#");
      const on = pick();
      const r = el.getBoundingClientRect();
      const again = window.__tabSeen.includes(el);
      window.__tabSeen.push(el);
      // フォーカスのない状態と比べる（いったん外して戻す。キーボードで来たので印は戻る）。
      el.blur();
      const off = pick();
      el.focus({ preventScroll: true });
      return { name, tag: el.tagName.toLowerCase(), cls: String(el.className).slice(0, 40), x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height), ring: on !== off, inView: r.bottom > 0 && r.top < innerHeight, again };
    })()`);
    if (!s || s.again) break;
    steps.push(s);
  }
  // 順番を描く。
  await t.evaluate(`(() => { window.__auditClear?.(); const layer = document.createElement("div"); layer.style.cssText = "position:fixed;inset:0;pointer-events:none;z-index:99999"; for (const [i, s] of ${js(steps)}.entries()) { const d = document.createElement("div"); d.style.cssText = "position:absolute;left:" + s.x + "px;top:" + s.y + "px;width:" + s.w + "px;height:" + s.h + "px;outline:1.5px solid " + (s.ring ? "rgb(80,220,120)" : "rgb(255,80,80)"); const n = document.createElement("span"); n.textContent = i + 1; n.style.cssText = "position:absolute;left:0;top:0;font:bold 11px/13px monospace;color:#000;background:" + (s.ring ? "rgb(80,220,120)" : "rgb(255,80,80)") + ";padding:0 3px"; d.append(n); layer.append(d); } document.body.append(layer); window.__auditClear = () => { layer.remove(); window.__auditClear = null; }; return true; })()`);
  await t.screenshot(path.join(dir, `${screen}-tab.png`));
  await t.evaluate("window.__auditClear?.(), true");
  fs.writeFileSync(path.join(dir, `${screen}-tab.json`), JSON.stringify(steps, null, 1));
  const noRing = steps.filter((s) => !s.ring);
  console.log(`  ${screen}: Tab で ${steps.length} か所、印が見えない ${noRing.length}${noRing.length ? "（" + noRing.slice(0, 6).map((s) => s.name).join("、") + "）" : ""}`);
  return steps;
}

/**
 * マウスを乗せたときに見た目が変わるか。押せるもの（最大 max 個）の真ん中に本物のマウスを動かし、
 * その要素と中身の色・背景・影・透明度・変形・下線が、乗せる前と違うかを見る。結果は <画面>-hover.json。
 */
export async function hoverCheck(t, screen, max = 80) {
  const dir = OUT(t.ROOT);
  const r = JSON.parse(fs.readFileSync(path.join(dir, `${screen}.json`), "utf8"));
  const targets = r.items.filter((a) => a.kind === "click" && !a.disabled).slice(0, max);
  const snap = String.raw`((x, y) => {
    let el = document.elementFromPoint(x, y);
    const parts = [];
    for (let e = el, n = 0; e && n < 4; e = e.parentElement, n++) {
      const cs = getComputedStyle(e);
      const pa = getComputedStyle(e, "::after"), pb = getComputedStyle(e, "::before");
      parts.push([cs.backgroundColor, cs.backgroundImage.slice(0, 40), cs.backgroundSize, cs.color, cs.boxShadow, cs.opacity, cs.transform, cs.textDecorationLine, cs.borderColor, cs.filter, pa.content, pa.backgroundColor, pb.content].join(","));
    }
    return parts.join("|");
  })`;
  // Tab でたどったあとは画面が動いているので、測ったときと同じく先頭へ戻す。
  await t.evaluate(`(document.activeElement?.blur(), [...document.querySelectorAll("*")].forEach((e) => { if (e.scrollTop) e.scrollTop = 0; }), true)`);
  await t.sleep(300);
  await t.mouse("mouseMoved", 2, 2);
  const out = [];
  for (const a of targets) {
    const x = a.x + a.w / 2, y = a.y + a.h / 2;
    // 画面の外（下の端より下など）にあって、マウスを乗せられないものは数えない。
    const inView = await t.evaluate(`((x, y) => x >= 0 && y >= 0 && x < innerWidth && y < innerHeight)(${x}, ${y})`);
    if (!inView) continue;
    const before = await t.evaluate(`${snap}(${x}, ${y})`);
    await t.mouse("mouseMoved", x, y);
    await t.sleep(220);
    const after = await t.evaluate(`${snap}(${x}, ${y})`);
    await t.mouse("mouseMoved", 2, 2);
    await t.sleep(120);
    out.push({ name: a.name, path: a.path, w: a.w, h: a.h, changes: before !== after });
  }
  fs.writeFileSync(path.join(dir, `${screen}-hover.json`), JSON.stringify(out, null, 1));
  const none = out.filter((o) => !o.changes);
  console.log(`  ${screen}: 乗せて変わらない ${none.length}/${out.length}${none.length ? "（" + [...new Set(none.map((o) => o.name || o.path.split(" > ").pop()))].slice(0, 8).join("、") + "）" : ""}`);
  return out;
}
