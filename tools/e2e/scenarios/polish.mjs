// 見た目の決まりが、画面によってばらつかないか。
// 1 スクロールする欄：どの画面でもスクロールバーを出さず、続きがある側の端だけフェードする（動きの方針の板の 7）。
// 2 動きの順番：ジャケットが動いている間は、名前や操作を出さない。着いてから出す（板の 2・3）。
import { check, freshApp, step } from "./lib.mjs";

// 今の画面のスクロールする欄を全部調べる。ダイアログの箱そのものは除く（中の欄は調べる）。
const SCAN = `(() => {
  const out = [];
  for (const el of document.querySelectorAll("body *")) {
    const cs = getComputedStyle(el);
    if (!/auto|scroll/.test(cs.overflowY) || el.matches(".c-dialog, .pg .hero") || !el.getClientRects().length) continue;
    const name = el.tagName.toLowerCase() + "." + [...el.classList].filter((c) => !["efade", "ft", "fb"].includes(c)).join(".");
    out.push({
      name,
      edge: el.classList.contains("efade"),
      bar: el.offsetWidth - el.clientWidth - parseFloat(cs.borderLeftWidth) - parseFloat(cs.borderRightWidth),
      over: el.scrollHeight > el.clientHeight + 1,
      ft: el.classList.contains("ft"),
      fb: el.classList.contains("fb"),
      top: el.scrollTop,
      mask: cs.maskImage || cs.webkitMaskImage,
    });
  }
  return out;
})()`;

export default async function (t) {
  const problems = [];
  const seen = new Set();
  const look = async (screen) => {
    await t.sleep(700);
    const list = await t.evaluate(SCAN);
    for (const s of list) {
      seen.add(`${screen}: ${s.name}${s.over ? "（続きあり）" : ""}`);
      if (!s.edge) problems.push(`${screen}: ${s.name} に端のフェードが付いていない`);
      if (s.bar > 0) problems.push(`${screen}: ${s.name} にスクロールバー（${s.bar}px）`);
      if (s.over && s.top < 1 && !s.fb) problems.push(`${screen}: ${s.name} は下に続きがあるのに下の端がフェードしていない`);
      if (!s.over && (s.ft || s.fb)) problems.push(`${screen}: ${s.name} は続きがないのにフェードしている`);
      if (!s.mask || s.mask === "none") problems.push(`${screen}: ${s.name} に mask が効いていない`);
    }
    // 押せる物は 24 px 角より小さくしない（操作の決まり）。
    const small = await t.evaluate(`(() => {
      const out = [];
      for (const el of document.querySelectorAll("button, a[href], input:not([type=hidden]), select, [role=button], [role=tab], [role=slider], [role=menuitem], [tabindex='0']")) {
        if (!el.getClientRects().length || el.closest("[aria-hidden=true]")) continue;
        const r = el.getBoundingClientRect();
        if (r.bottom <= 0 || r.top >= innerHeight || r.right <= 0 || r.left >= innerWidth) continue;
        if (r.width < 24 || r.height < 24) out.push((el.getAttribute("aria-label") || el.innerText || el.className).slice(0, 20) + " " + Math.round(r.width) + "x" + Math.round(r.height));
      }
      return [...new Set(out)];
    })()`);
    for (const x of small) problems.push(`${screen}: 押せる範囲が小さい ${x}`);
    // 続きがある欄は、いちばん下まで送ると下の端のフェードが外れ、上の端に付く。
    const flips = await t.evaluate(`(async () => {
      const r = [];
      for (const el of document.querySelectorAll(".efade")) {
        if (el.scrollHeight <= el.clientHeight + 1 || !el.getClientRects().length) continue;
        const keep = el.scrollTop;
        el.scrollTop = el.scrollHeight;
        await new Promise((ok) => setTimeout(ok, 80));
        r.push({ name: el.className, ft: el.classList.contains("ft"), fb: el.classList.contains("fb") });
        el.scrollTop = keep;
        await new Promise((ok) => setTimeout(ok, 80));
      }
      return r;
    })()`);
    for (const f of flips) if (!f.ft || f.fb) problems.push(`${screen}: ${f.name} をいちばん下まで送っても端が切り替わらない（上 ${f.ft}・下 ${f.fb}）`);
  };
  const home = async () => {
    for (let i = 0; i < 5 && !(await t.evaluate(`mto.has("おすすめ")`)); i++) {
      await t.press("Escape");
      await t.sleep(400);
    }
  };

  await step("起動", () => freshApp(t));

  await step("ホームの区切りの見出しは、どれも同じ大きさ", async () => {
    const sizes = await t.evaluate(`[...document.querySelectorAll(".body main.home h2")].map((h) => h.innerText + " " + getComputedStyle(h).fontSize + " " + getComputedStyle(h).fontWeight)`);
    check(new Set(sizes.map((x) => x.split(" ").slice(-2).join(" "))).size === 1, "同じ大きさと太さ", sizes);
  });

  await step("アルバムの再生ボタンにフェードがかからない", async () => {
    await t.evaluate(`mto.click('[data-album="Hikari/夜明けの手前"] .a1')`);
    await t.waitFor(`!!document.querySelector(".pg.alp .row2 .c-btn.primary")`, 5000);
    await t.sleep(700);
    const masks = await t.evaluate(`(() => { const out = []; for (let e = document.querySelector(".pg.alp .row2 .c-btn.primary"); e; e = e.parentElement) { const m = getComputedStyle(e).maskImage; if (m && m !== "none") out.push(e.className); } return out; })()`);
    check(masks.length === 0, "再生ボタンの上の要素に mask がない", masks);
    await home();
  });

  await step("どの画面でも、スクロールバーを出さず端だけフェードする", async () => {
    await look("ホーム");
    await t.evaluate(`mto.click("すべて見る")`);
    await look("すべて見る");
    await home();
    await t.evaluate(`mto.click('[data-album="Hikari/夜明けの手前"] .a1')`);
    await look("アルバム");
    await t.evaluate(`mto.click(".pg.alp .art .lnk")`);
    await look("アーティスト");
    await home();
    await t.evaluate(`mto.click("最近追加した曲")`);
    await look("まとめ");
    await t.evaluate(`mto.click(".pg.alp .row2 .c-btn.primary")`);
    await t.sleep(300);
    await t.evaluate(`mto.invoke("player_toggle")`);
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await look("再生中");
    await t.press("Escape");
    await home();
    await t.evaluate(`mto.click("設定")`);
    await look("設定");
    await home();
    await t.evaluate(`mto.click("新しいプレイリスト")`);
    await t.sleep(500);
    await t.press("Escape");
    await look("プレイリスト");
    await t.evaluate(`mto.click("曲を編集…")`);
    await look("曲を編集");
    await t.press("Escape");
    await home();
    await t.rightClick('[data-album="Mio/Hi-Res Sketches"]');
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    await t.evaluate(`mto.click("アルバムの情報…")`);
    await look("アルバムの情報");
    await t.press("Escape");
    await t.evaluate(`mto.type("ライブラリを検索", "a")`);
    await look("検索の候補");
    await t.evaluate(`mto.type("ライブラリを検索", "")`);
    console.log("\n    調べた欄：\n    " + [...seen].join("\n    "));
    check(problems.length === 0, "ばらつき", problems);
  });

  // 要素の不透明度を、動きの途中（ms）で測る。
  const opacityAt = async (sel) => t.evaluate(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); return el ? +getComputedStyle(el).opacity : null; })()`);

  // 動いているジャケット。アプリのいちばん上の層（body の直下）にあり、上に削る物（mask・clip・はみ出しを切る枠）がないこと。
  const flying = () => t.evaluate(`(() => {
    const list = document.getAnimations().map((x) => x.effect?.target).filter((el) => el && el.parentElement === document.body && el.style.position === "fixed");
    if (!list.length) return { ok: false, why: "いちばん上の層で動いているジャケットがない" };
    const el = list[0];
    const cs = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    if (+cs.zIndex < 50) return { ok: false, why: "重なりの順が低い " + cs.zIndex };
    if (cs.maskImage !== "none" || cs.clipPath !== "none") return { ok: false, why: "自分に mask か clip がある" };
    const line = (w, st) => parseFloat(w) > 0 && st !== "none";
    if (line(cs.borderTopWidth, cs.borderTopStyle) || line(cs.outlineWidth, cs.outlineStyle) || (cs.boxShadow !== "none" && cs.boxShadow.includes("inset")))
      return { ok: false, why: "枠・縁が付いている " + cs.borderTopWidth + " " + cs.outlineWidth + " " + cs.boxShadow };
    return { ok: true, w: Math.round(r.width) };
  })()`);

  // 動いている物（keep）のほかに、画面に見えている文字があれば並べる。文字の見え方は、上の要素すべての不透明度を掛けたもの。
  const shownText = (rootSel, keepSel) => t.evaluate(`(() => {
    const root = document.querySelector(${JSON.stringify(rootSel)});
    const keep = ${JSON.stringify(keepSel)} ? document.querySelector(${JSON.stringify(keepSel)}) : null;
    if (!root) return ["画面が見つからない"];
    const out = [];
    const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let n = w.nextNode(); n; n = w.nextNode()) {
      const txt = n.textContent.trim();
      const el = n.parentElement;
      if (!txt || !el || (keep && keep.contains(el)) || !el.getClientRects().length) continue;
      const r = el.getBoundingClientRect();
      if (r.bottom < 0 || r.top > innerHeight) continue;
      let o = 1;
      for (let e = el; e && e !== document.body; e = e.parentElement) o *= +getComputedStyle(e).opacity;
      if (o > 0.05) out.push(txt.slice(0, 20) + "（" + o.toFixed(2) + "）");
    }
    return out;
  })()`);

  await step("アルバムを開くとき：ジャケットが着くまで、文字は 1 つも出ない", async () => {
    await home();
    await t.sleep(500);
    await t.evaluate(`document.querySelector('.body [data-album="Mio/Hi-Res Sketches"]').click(), true`);
    await t.sleep(250);
    const fly = await flying();
    const mid = await shownText(".body", null);
    await t.sleep(600);
    const end = await shownText(".body", null);
    check(fly.ok, "ジャケットはいちばん上の層で動き、削られない", fly);
    check(mid.length === 0, "動いている間（250 ms）は出ていない", mid);
    check(end.length > 3, "着いたあと（850 ms）は出ている", end.length);
    check(!(await flying()).ok, "着いたら写しは消えている");
  });

  await step("ホームへ戻るとき：ジャケットが着くまで、見出し（最近追加したアルバム）も名前も出ない", async () => {
    await t.evaluate(`mto.click("戻る")`);
    await t.sleep(250);
    const fly = await flying();
    const mid = await shownText(".body", null);
    await t.sleep(600);
    const end = await shownText(".body", null);
    check(fly.ok, "ジャケットはいちばん上の層で動き、削られない", fly);
    check(mid.length === 0, "動いている間（250 ms）は出ていない", mid);
    check(end.some((x) => x.startsWith("最近追加したアルバム")), "着いたあとは見出しが出ている", end.slice(0, 6));
  });

  await step("「すべて見る」から開いて戻るときも、ジャケットが動き、着くまで文字は出ない", async () => {
    await t.evaluate(`mto.click("すべて見る")`);
    await t.waitFor(`!mto.has("おすすめ")`, 5000);
    await t.sleep(800);
    await t.evaluate(`(() => { const c = document.querySelector('.body [data-album="Northwind/Harbor Lights"]'); c.focus(); c.click(); return true; })()`);
    await t.sleep(200);
    const open = await flying();
    await t.sleep(700);
    await t.evaluate(`mto.click("戻る")`);
    await t.sleep(200);
    const back = await flying();
    await t.sleep(50);
    const mid = await shownText(".body", null);
    check(open.ok, "開くときジャケットが動いている（ページが傾くのではなく）", open);
    check(back.ok, "戻るときジャケットが動いている", back);
    await t.sleep(600);
    const end = await shownText(".body", null);
    check(mid.length === 0, "動いている間（250 ms）は出ていない", mid);
    check(end.length > 3, "着いたあとは出ている", end.length);
    await home();
  });

  await step("ホームの下の「すべてのアルバム」から開いて戻るときも、ジャケットが動き、着くまで文字は出ない", async () => {
    await t.evaluate(`document.querySelector(".body main.home").scrollTop = 99999, true`);
    await t.sleep(500);
    await t.evaluate(`(() => { const l = document.querySelectorAll('.body [data-album="Mio/Hi-Res Sketches"]'); const c = l[l.length - 1]; c.focus(); c.click(); return true; })()`);
    await t.sleep(200);
    const moving = await flying();
    check(moving.ok, "開くときジャケットがいちばん上の層で動いている", moving);
    await t.sleep(700);
    await t.evaluate(`mto.click("戻る")`);
    await t.sleep(200);
    const back = await flying();
    const target = await t.evaluate(`(() => { const l = document.querySelectorAll('.body [data-album="Mio/Hi-Res Sketches"] .cv'); return l[l.length - 1]?.style.visibility; })()`);
    const mid = await shownText(".body", null);
    check(back.ok, "戻るときジャケットがいちばん上の層で動いている", back);
    check(target === "hidden", "着く先は「すべてのアルバム」のカード（動いている間は本物を隠す）", target);
    check(mid.length === 0, "動いている間は文字が出ていない", mid);
    await t.sleep(700);
    await t.evaluate(`document.querySelector(".body main.home").scrollTop = 0, true`);
  });

  for (const [name, card] of [["まとめ（最近追加した曲）", "mix:最近追加した曲"], ["プレイリスト", null]]) {
    await step(`${name}も、開くとき・戻るときに 2×2 のジャケットがいちばん上の層で動き、着くまで文字は出ない`, async () => {
      await home();
      let sel = card ? `.body [data-card="${card}"]` : null;
      if (!sel) {
        // プレイリストがなければ作る。
        sel = await t.evaluate(`document.querySelector('.body [data-card^="playlist:"]') ? '.body [data-card^="playlist:"]' : null`);
        if (!sel) {
          await t.evaluate(`mto.click("新しいプレイリスト")`);
          await t.sleep(600);
          await t.press("Escape");
          await t.sleep(400);
          await home();
          sel = '.body [data-card^="playlist:"]';
        }
      }
      await t.sleep(500);
      await t.evaluate(`(() => { const c = document.querySelector(${JSON.stringify(sel)}); c.focus(); c.click(); return true; })()`);
      await t.sleep(230);
      const open = await flying();
      const openText = await shownText(".body", null);
      await t.sleep(700);
      const hero = await t.evaluate(`!!document.querySelector(".pg.alp .hero .big.mx4[data-cover]")`);
      await t.evaluate(`mto.click("戻る")`);
      await t.sleep(230);
      const back = await flying();
      const backText = await shownText(".body", null);
      await t.sleep(700);
      check(hero, "アルバムと同じ並びの画面（左に大きな 2×2）", hero);
      check(open.ok && open.w > 150, "開くとき動いている", open);
      check(openText.length === 0, "開くとき、着くまで文字は出ない", openText);
      check(back.ok, "戻るとき動いている", back);
      check(backText.length === 0, "戻るとき、着くまで文字は出ない", backText);
    });
  }

  await step("再生中の画面を開くとき：広がり終わるまで、曲名も再生待ちも出ない", async () => {
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await t.sleep(250);
    const fly = await flying();
    check(fly.ok, "ジャケットはいちばん上の層で動き、広がる画面の縁に削られない", fly);
    const mid = await shownText(".stg", null);
    await t.sleep(600);
    const end = await shownText(".stg", null);
    check(mid.length === 0, "広がっている間（250 ms）は出ていない", mid);
    check(end.length > 3, "広がったあとは出ている", end.length);
    await t.press("Escape");
    await t.sleep(600);
  });

  await step("戻るボタンを続けて 2 回押しても（どの画面でも同じ場所にあるので）、戻るのは 1 つだけ", async () => {
    // アルバム → アーティスト → アルバムと進み、同じ場所の戻るボタンを 0.12〜0.5 秒あけて 2 回押す。
    const where = `document.querySelector(".body .pg.alp") ? "アルバム" : document.querySelector(".body .abk") ? "アーティスト" : "ホーム"`;
    for (const gap of [120, 500]) {
      await home();
      await t.sleep(400);
      await t.evaluate(`mto.click('[data-album="Hikari/夜明けの手前"] .a1')`);
      await t.sleep(900);
      await t.evaluate(`mto.click(".body .pg.alp .lnk")`);
      await t.sleep(900);
      await t.evaluate(`mto.click(".body [data-album] .a1")`);
      await t.sleep(900);
      const p = await t.evaluate(`mto.center(".body .backbar button")`);
      for (let i = 0; i < 2; i++) {
        await t.mouse("mouseMoved", p.x, p.y);
        await t.mouse("mousePressed", p.x, p.y, 1);
        await t.mouse("mouseReleased", p.x, p.y, 0);
        await t.sleep(gap);
      }
      await t.sleep(900);
      const after = await t.evaluate(where);
      check(after === "アーティスト", `${gap} ms あけて 2 回押しても、アーティストまでしか戻らない`, after);
    }
  });

  await step("設定の歯車：もう一度押すと閉じて、来た画面へ戻る", async () => {
    await t.evaluate(`document.querySelector('.body [data-album="Hikari/夜明けの手前"]').click(), true`);
    await t.waitFor(`document.querySelector(".pg.alp h1")?.innerText === "夜明けの手前"`, 5000);
    await t.sleep(600);
    await t.evaluate(`mto.click("設定")`);
    await t.waitFor(`!document.querySelector(".pg.alp")`, 5000);
    await t.sleep(600);
    await t.evaluate(`mto.click("設定")`);
    await t.waitFor(`document.querySelector(".pg.alp h1")?.innerText === "夜明けの手前"`, 5000);
  });
}
