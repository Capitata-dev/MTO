// 細かい作りの確かめ。
// 1 再生待ちの曲は 1 回押せば流れる（流すための一覧なので、ダブルクリックは要らない）。
// 2 再生待ちが終わって自動再生に入ったら、見出しは「自動再生」（流していたアルバムの名前ではない）。
// 3 右クリック：自分のメニューがない所でブラウザのメニューを出さない。文字を打つ欄は編集のメニュー。
// 4 「A feat. B, C」のようなアーティスト名は 1 人ずつに分かれ、それぞれ押せる。検索でも見つかる。
// 5 入りきらない長い曲名は流れる。
import { check, freshApp, step } from "./lib.mjs";
import { js } from "../jslit.mjs";

export default async function (t) {
  const hold = () => t.evaluate(`mto.invoke("player_state").then((p) => p?.playing ? mto.invoke("player_toggle") : p)`);
  const heads = () => t.evaluate(`[...document.querySelectorAll(".qc2 .qs2")].map((x) => x.innerText.trim())`);

  await step("起動して、アルバムを流し、再生中の画面を開く", async () => {
    await freshApp(t);
    await t.evaluate(`mto.invoke("player_play", { album: "Hikari/夜明けの手前", ids: [], start: 0 })`);
    await t.sleep(400);
    await hold();
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await t.waitFor(`document.querySelectorAll(".qc2 .qr2").length > 3`, 5000);
    await t.sleep(600);
  });

  await step("再生待ちの曲は 1 回押せば流れる", async () => {
    const want = await t.evaluate(`document.querySelectorAll(".qc2 .qr2:not(.now):not(.auto)")[1].querySelector(".t").innerText`);
    const p = await t.evaluate(`(() => { const b = document.querySelectorAll(".qc2 .qr2:not(.now):not(.auto)")[1].querySelector(".t").getBoundingClientRect(); return { x: b.left + 10, y: b.top + b.height / 2 }; })()`);
    await t.mouse("mouseMoved", p.x, p.y);
    await t.mouse("mousePressed", p.x, p.y, 1);
    await t.mouse("mouseReleased", p.x, p.y, 0);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.title === ${js(want)})`, 5000);
    await hold();
  });

  await step("これから自動再生で流す曲も、1 回押せば流れる", async () => {
    const want = await t.evaluate(`document.querySelector(".qc2 .qr2.auto .t")?.innerText`);
    check(!!want, "自動再生の曲が並んでいる", want);
    await t.evaluate(`document.querySelector(".qc2 .qr2.auto").click(), true`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.title === ${js(want)})`, 5000);
    await hold();
  });

  await step("自動再生に入ったら、見出しは「自動再生」で、アルバムの名前は出ない", async () => {
    // 1 曲だけ流して次へ進め、自動再生に入れる。
    await t.evaluate(`mto.invoke("player_play", { album: "Mio/Hi-Res Sketches", ids: [], start: 1 })`);
    await t.sleep(300);
    await t.evaluate(`mto.invoke("player_next")`);
    await t.sleep(300);
    await t.evaluate(`mto.invoke("player_next")`);
    await t.sleep(300);
    await hold();
    const q = await t.evaluate(`mto.invoke("player_queue")`);
    check(q.items[q.current]?.auto === true, "今の曲は自動再生で入った曲", q.items[q.current]);
    await t.waitFor(`[...document.querySelectorAll(".qc2 .qs2")].some((x) => x.innerText.trim() === "自動再生")`, 5000);
    const h = await heads();
    check(!h.some((x) => x.includes("Hi-Res Sketches")), "アルバムの名前の見出しがない", h);
    await t.press("Escape");
    await t.sleep(500);
  });

  await step("右クリック：メニューのない所ではブラウザのメニューを出さず、文字の欄では編集のメニュー", async () => {
    const blank = await t.evaluate(`(() => { const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 600, clientY: 200 }); document.querySelector("header.topbar .logo").dispatchEvent(e); return e.defaultPrevented; })()`);
    check(blank === true, "ブラウザのメニューを止めた", blank);
    await t.sleep(200);
    check(!(await t.evaluate(`mto.has("[role=menu]")`)), "何も出さない");
    await t.evaluate(`mto.type("ライブラリを検索", "abc")`);
    await t.rightClick("header .search input");
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    const items = await t.evaluate(`[...document.querySelectorAll("[role=menuitem]")].map((x) => x.innerText.split("\\n")[0].trim())`);
    check(JSON.stringify(items) === JSON.stringify(["切り取り", "コピー", "貼り付け", "すべて選ぶ"]), "編集のメニュー", items);
    await t.evaluate(`mto.click("すべて選ぶ")`);
    const sel = await t.evaluate(`(() => { const i = document.querySelector("header .search input"); return i.selectionEnd - i.selectionStart; })()`);
    check(sel === 3, "すべて選ばれた", sel);
    await t.evaluate(`mto.type("ライブラリを検索", "")`);
    await t.press("Escape");
  });

  await step("アーティスト名は 1 人ずつに分かれる", async () => {
    const r = await t.evaluate(`import("/src/format.ts").then((m) => ({
      a: m.artistParts("Céline Dion feat. Kenny Bobien, Maria Christensen"),
      b: m.splitArtists("Céline Dion with Luciano Pavarotti"),
      c: m.splitArtists("AC/DC"),
      d: m.splitArtists("Various Artists"),
      e: m.splitArtists("Brownstone & Diana King"),
    }))`);
    check(JSON.stringify(r.a) === JSON.stringify(["Céline Dion", " feat. ", "Kenny Bobien", ", ", "Maria Christensen"]), "feat. と ,", r.a);
    check(JSON.stringify(r.b) === JSON.stringify(["Céline Dion", "Luciano Pavarotti"]), "with", r.b);
    check(JSON.stringify(r.c) === JSON.stringify(["AC/DC"]), "AC/DC はそのまま", r.c);
    check(JSON.stringify(r.d) === JSON.stringify(["Various Artists"]), "1 人はそのまま", r.d);
    check(JSON.stringify(r.e) === JSON.stringify(["Brownstone", "Diana King"]), "&", r.e);
  });

  await step("検索でアーティストが見つかり、押すとアーティストの画面", async () => {
    await t.evaluate(`mto.type("ライブラリを検索", "north")`);
    await t.waitFor(`!!document.querySelector(".sr .ar1")`, 3000);
    await t.evaluate(`document.querySelector(".sr .ar1").click(), true`);
    await t.waitFor(`document.querySelector(".body h1")?.innerText === "Northwind"`, 5000);
    await t.evaluate(`mto.type("ライブラリを検索", "")`);
    await t.press("Escape");
    await t.sleep(500);
  });

  await step("入りきらない長い曲名は流れ、入りきる曲名は動かない", async () => {
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await t.waitFor(`!!document.querySelector(".stg .song")`, 5000);
    await t.sleep(700);
    const short = await t.evaluate(`document.querySelector(".stg .song").classList.contains("mq-on")`);
    check(short === false, "短い曲名は動かない", short);
    // 曲名を長くして、流れ始めるか見る。
    await t.evaluate(`(() => { const s = document.querySelector(".stg .song .mq-in"); s.textContent = "とても長い曲名 ".repeat(12); return true; })()`);
    await t.sleep(300);
    const long = await t.evaluate(`(() => { const el = document.querySelector(".stg .song"); return { on: el.classList.contains("mq-on"), anim: getComputedStyle(el.firstElementChild).animationName }; })()`);
    check(long.on && long.anim === "mq", "長い曲名は流れる", long);
    await t.press("Escape");
  });

  await step("シャッフルを押すと、再生待ちの並びがその場で入れ替わる。「次に再生」の曲は先頭のまま", async () => {
    await t.evaluate(`mto.invoke("player_set_shuffle", { on: false })`);
    await t.evaluate(`mto.invoke("player_play", { album: "Various Artists/Test Soundtrack", ids: [], start: 0 })`);
    await t.sleep(300);
    await hold();
    await t.evaluate(`mto.invoke("player_play_next", { album: "Mio/Hi-Res Sketches", ids: [] })`);
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await t.waitFor(`document.querySelectorAll(".qc2 .qr2:not(.auto)").length >= 8`, 5000);
    await t.sleep(600);
    const rows = () => t.evaluate(`[...document.querySelectorAll(".qc2 .qr2:not(.auto) .t")].map((x) => x.innerText)`);
    const before = await rows();
    await t.evaluate(`(() => { [...document.querySelectorAll(".stg button")].find((x) => x.getAttribute("aria-label") === "シャッフル").click(); return true; })()`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p.shuffle)`, 3000);
    await t.sleep(500);
    const after = await rows();
    check(JSON.stringify(after) !== JSON.stringify(before), "並びが変わった", { before, after });
    check(after[0] === before[0], "今の曲はそのまま", { before: before[0], after: after[0] });
    check(JSON.stringify(after.slice(1, 3)) === JSON.stringify(["Sketch 1", "Sketch 2"]), "次に再生の曲は先頭のまま", after.slice(0, 4));
    check(JSON.stringify([...after].sort()) === JSON.stringify([...before].sort()), "曲は増えも減りもしない", { before, after });
    await t.evaluate(`(() => { [...document.querySelectorAll(".stg button")].find((x) => x.getAttribute("aria-label") === "シャッフル").click(); return true; })()`);
    await t.waitFor(`mto.invoke("player_state").then((p) => !p.shuffle)`, 3000);
    await t.sleep(500);
    check(JSON.stringify(await rows()) === JSON.stringify(before), "切ると元の並び", { before, now: await rows() });
    await t.press("Escape");
  });
}
