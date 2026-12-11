// 画面の移り方の板のとおりに、進んで戻れるか。押した画面から進み、「戻る」・Esc・Alt+← のどれでも
// 来た画面へ戻る。ダイアログやメニューが開いているときの Esc は、そちらだけを閉じる。
import { check, freshApp, step } from "./lib.mjs";
import { js } from "../jslit.mjs";

// 今いる画面の名前。ホーム・再生中・それ以外は見出し。
const WHERE = `(() => {
  if (document.querySelector(".stg")) return "再生中";
  if (mto.has("おすすめ")) return "ホーム";
  const h = [...document.querySelectorAll(".body h1, .body h2.t-title")].find(mto.visible);
  return h ? h.innerText.trim() : "?";
})()`;

export default async function (t) {
  const where = () => t.evaluate(WHERE);
  const at = async (name, what = "") => {
    try {
      await t.waitFor(`${WHERE} === ${js(name)}`, 5000);
    } catch {
      check(false, `${what || name} にいる`, await where());
    }
    await t.sleep(450); // 画面の動きが終わるまで
  };
  // 戻った直後（0.6 秒）の「戻る」は二重押しとして受けないので、人の操作と同じく少し間をあけて押す。
  const gap = () => t.sleep(650);
  const backBtn = async () => { await gap(); await t.evaluate(`mto.click("戻る")`); };
  const esc = async () => { await gap(); await t.press("Escape"); };
  const altLeft = async () => { await gap(); await t.evaluate(`mto.key("ArrowLeft", { altKey: true })`); };
  const openAlbum = (key) => t.evaluate(`mto.click('[data-album="${key}"] .a1')`);

  await step("起動", () => freshApp(t));

  await step("ホーム → アルバム →「戻る」でホーム", async () => {
    await openAlbum("Hikari/夜明けの手前");
    await at("夜明けの手前");
    await backBtn();
    await at("ホーム");
  });

  await step("ホーム → アルバム → Esc でホーム、Alt+← でも戻る", async () => {
    await openAlbum("Hikari/夜明けの手前");
    await at("夜明けの手前");
    await esc();
    await at("ホーム", "Esc で");
    await openAlbum("Hikari/夜明けの手前");
    await at("夜明けの手前");
    await altLeft();
    await at("ホーム", "Alt+← で");
  });

  await step("「すべて見る」→ アルバム → 戻ると一覧、もう一度戻るとホーム", async () => {
    await t.evaluate(`mto.click("すべて見る")`);
    await t.waitFor(`${WHERE} !== "ホーム"`, 5000).catch(() => {});
    const list = await where();
    check(list !== "ホーム" && list !== "?", "一覧が開く", list);
    await t.sleep(450);
    await t.evaluate(`mto.click('.body .grid [data-album="Mio/Hi-Res Sketches"] .a1')`);
    await at("Hi-Res Sketches");
    await backBtn();
    await at(list, "一覧に戻る");
    await esc();
    await at("ホーム");
  });

  await step("アルバム → アーティスト → 別のアルバム → 戻る、戻る、戻る", async () => {
    await openAlbum("Hikari/夜明けの手前");
    await at("夜明けの手前");
    await t.evaluate(`mto.click(".pg.alp .art .lnk")`);
    await at("Hikari", "アーティストの画面");
    const other = await t.evaluate(`(() => { const c = [...document.querySelectorAll(".body [data-album]")].find((x) => !x.dataset.album.endsWith("夜明けの手前")); return c ? c.dataset.album : null; })()`);
    if (other) {
      await t.evaluate(`mto.click('.body [data-album="${other}"] .a1')`);
      await at(other.split("/").slice(1).join("/"));
      await backBtn();
      await at("Hikari", "アーティストに戻る");
    }
    await backBtn();
    await at("夜明けの手前", "アルバムに戻る");
    await backBtn();
    await at("ホーム");
  });

  await step("まとめ → 戻るとホーム", async () => {
    await t.evaluate(`mto.click("最近追加した曲")`);
    await at("最近追加した曲");
    await backBtn();
    await at("ホーム");
  });

  await step("アルバムで「再生」→ 画面はそのまま → バーから再生中 → 閉じるとアルバム", async () => {
    await openAlbum("Hikari/夜明けの手前");
    await at("夜明けの手前");
    await t.waitFor(`document.querySelector(".pg.alp .row2 .c-btn.primary")?.disabled === false`, 5000);
    await t.evaluate(`mto.click(".pg.alp .row2 .c-btn.primary")`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.playing)`, 5000);
    await at("夜明けの手前", "再生を押してもアルバムのまま");
    await t.evaluate(`mto.invoke("player_toggle")`);
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await at("再生中");
    await t.evaluate(`mto.click(".stg .hd2 .c-btn")`);
    await at("夜明けの手前", "閉じるボタンでアルバムに戻る");
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await at("再生中");
    await esc();
    await at("夜明けの手前", "Esc でアルバムに戻る");
  });

  await step("再生中 → アーティスト → 戻ると再生中ではなく、その下にあった画面", async () => {
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await at("再生中");
    await t.evaluate(`mto.click(".stg .art .lnk")`);
    await at("Hikari", "アーティストの画面");
    await backBtn();
    await at("夜明けの手前", "再生中を開く前の画面に戻る");
    await backBtn();
    await at("ホーム");
  });

  await step("設定 → 戻ると開く前の画面", async () => {
    await openAlbum("Hikari/夜明けの手前");
    await at("夜明けの手前");
    await t.evaluate(`mto.click("設定")`);
    await t.waitFor(`${WHERE} !== "夜明けの手前"`, 5000);
    await t.sleep(450);
    await esc();
    await at("夜明けの手前", "設定から Esc でアルバムに戻る");
    await backBtn();
    await at("ホーム");
  });

  await step("メニューとダイアログの Esc は、それだけを閉じる", async () => {
    await openAlbum("Hikari/夜明けの手前");
    await at("夜明けの手前");
    await t.rightClick(".pg.alp .tc .tr");
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    await esc();
    await t.waitFor(`!mto.has("[role=menu]")`, 3000);
    await at("夜明けの手前", "メニューを閉じてもアルバムのまま");
    await t.evaluate(`mto.click("ほかの操作")`);
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    await t.evaluate(`mto.click("アルバムの情報…")`);
    await t.waitFor(`!!document.querySelector('[aria-modal="true"]')`, 3000);
    await esc();
    await t.waitFor(`!document.querySelector('[aria-modal="true"]')`, 3000);
    await at("夜明けの手前", "ダイアログを閉じてもアルバムのまま");
    await backBtn();
    await at("ホーム");
  });

  await step("新しいプレイリスト → 名前の欄で Esc は名前だけ → もう一度 Esc でホーム", async () => {
    await t.evaluate(`mto.click("新しいプレイリスト")`);
    await t.waitFor(`!!document.querySelector(".name-edit input")`, 5000);
    await t.sleep(450);
    await esc();
    await t.waitFor(`!document.querySelector(".name-edit input")`, 3000);
    await at("新しいプレイリスト", "名前の欄を閉じてもプレイリストのまま");
    await esc();
    await at("ホーム");
  });

  await step("プレイリスト一覧 → プレイリスト → 戻ると一覧 → 戻るとホーム", async () => {
    // ホームのプレイリストの列の「すべて見る」（前の段で 1 つ作ったので出ている）
    const opened = await t.evaluate(`(() => { const hs = [...document.querySelectorAll(".body h2")].filter((h) => h.innerText.trim() === "プレイリスト"); const sec = hs[0]?.closest("section"); const b = sec && [...sec.querySelectorAll("button")].find((x) => x.innerText.trim() === "すべて見る"); if (!b) return false; b.click(); return true; })()`);
    if ((await where()) === "ホーム" && !opened) check(false, "プレイリストの「すべて見る」がある", opened);
    await t.waitFor(`${WHERE} !== "ホーム"`, 5000);
    const list = await where();
    await t.sleep(450);
    // 前の段で作ったプレイリスト（名前は「新しいプレイリスト」）を開く。
    await t.evaluate(`mto.click("新しいプレイリスト")`);
    await at("新しいプレイリスト");
    if (await t.evaluate(`!!document.querySelector(".name-edit input")`)) {
      await esc(); // 名前の欄を閉じる
      await t.sleep(200);
    }
    await backBtn();
    await at(list, "プレイリストの一覧に戻る");
    await backBtn();
    await at("ホーム");
  });

  await step("検索から開いたアルバム → 戻ると開く前の画面", async () => {
    await t.evaluate(`mto.click("最近追加した曲")`);
    await at("最近追加した曲");
    await t.evaluate(`mto.type("ライブラリを検索", "白い朝")`);
    await t.waitFor(`!!document.querySelector(".sr [role=option]")`, 3000);
    await t.evaluate(`document.querySelector(".sr [role=option]").click(), true`);
    await at("夜明けの手前");
    await t.evaluate(`mto.type("ライブラリを検索", "")`);
    await backBtn();
    await at("最近追加した曲", "検索の前の画面に戻る");
    await backBtn();
    await at("ホーム");
  });

  await step("ホームを下までスクロール → アルバム → 戻ると同じ位置", async () => {
    const before = await t.evaluate(`(() => { const m = document.querySelector(".body main.home"); m.scrollTop = 400; return m.scrollTop; })()`);
    const key = await t.evaluate(`(() => { const box = document.querySelector(".body main.home").getBoundingClientRect(); const c = [...document.querySelectorAll(".body [data-album]")].find((x) => { const r = x.getBoundingClientRect(); return r.top > box.top + 20 && r.top < box.bottom - 200; }); return c?.dataset.album ?? JSON.stringify([box.top, box.bottom, [...document.querySelectorAll(".body [data-album]")].map((x) => Math.round(x.getBoundingClientRect().top))]); })()`);
    check(!!key && !key.startsWith("["), "見えているアルバムがある", key);
    // mto.click は押す前に要素を真ん中へスクロールするので、ここではそのまま押す。
    await t.evaluate(`document.querySelector('.body [data-album="${key}"]').click(), true`);
    await t.waitFor(`!mto.has("おすすめ")`, 5000);
    await t.sleep(500);
    await backBtn();
    await at("ホーム");
    const after = await t.evaluate(`document.querySelector(".body main.home").scrollTop`);
    check(Math.abs(after - before) < 4, "スクロールの位置が戻る", { before, after });
  });
}
