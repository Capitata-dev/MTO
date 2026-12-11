// 「操作の決まり」の板のとおりに押せるか。カードの名前でも開く、再生待ちの行をダブルクリックで移る、
// 再生位置の線をキーボードで動かす。
import { check, freshApp, playerState, step } from "./lib.mjs";
import { js } from "../jslit.mjs";

export default async function (t) {
  await step("起動", () => freshApp(t));

  await step("アルバムのカードは名前を押しても開く", async () => {
    await t.evaluate(`mto.click('[data-album="Hikari/夜明けの手前"] .a1')`);
    await t.waitFor(`document.querySelector(".pg.alp h1")?.innerText === "夜明けの手前"`);
  });

  await step("アルバムの再生ボタンは流すだけで、画面は変わらない", async () => {
    await t.waitFor(`document.querySelector(".pg.alp .row2 .c-btn.primary")?.disabled === false`, 5000);
    await t.evaluate(`mto.click(".pg.alp .row2 .c-btn.primary")`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.id && p.playing)`, 5000);
    await t.sleep(600);
    const still = await t.evaluate(`document.querySelector(".pg.alp h1")?.innerText === "夜明けの手前" && !document.querySelector(".stg")`);
    check(still, "アルバムの画面のまま", still);
  });

  await step("再生中の画面は下のバーから開き、Esc で閉じると元の画面に戻る", async () => {
    await t.evaluate(`mto.invoke("player_toggle")`);
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await t.waitFor(`!!document.querySelector(".stg")`, 5000);
    const icon = await t.evaluate(`document.querySelector(".stg .hd2 svg")?.dataset.icon ?? document.querySelector(".stg .hd2 .c-btn")?.innerHTML.includes("371.92")`);
    check(!!icon, "閉じる記号は下向き", icon);
    await t.press("Escape");
    // 開く前のアルバムの画面に戻る。
    await t.waitFor(`!document.querySelector(".stg") && !!document.querySelector(".pb") && document.querySelector(".pg.alp h1")?.innerText === "夜明けの手前"`, 5000);
    await t.sleep(650); // 戻った直後（0.6 秒）の「戻る」は、二重押しとして受けない
    await t.evaluate(`(mto.has("戻る") && mto.click("戻る"), true)`);
    await t.waitFor(`mto.has("おすすめ")`);
  });

  await step("再生待ちの行をダブルクリックすると、その曲へ移る", async () => {
    await t.evaluate(`mto.click("最近追加した曲")`);
    await t.waitFor(`document.querySelector(".pg.alp h1")?.innerText === "最近追加した曲"`);
    await t.evaluate(`mto.click(".pg.alp .row2 .c-btn.primary")`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.id && p.playing)`);
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await t.waitFor(`!!document.querySelector('.ql2 .qr2[data-qi="3"]')`);
    await t.sleep(600); // 下のバーから広がる動き（460 ms）が終わるまで
    const want = await t.evaluate(`document.querySelector('.ql2 .qr2[data-qi="3"] .t').innerText`);
    await t.doubleClick(`.ql2 .qr2[data-qi="3"]`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.title === ${js(want)})`, 5000);
    const p = await playerState(t);
    check(p.playing, "そのまま流れる", p);
  });

  await step("Enter でも移る", async () => {
    const want = await t.evaluate(`document.querySelector('.ql2 .qr2[data-qi="5"] .t').innerText`);
    await t.evaluate(`document.querySelector('.ql2 .qr2[data-qi="5"]').focus(), true`);
    await t.press("Enter");
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.title === ${js(want)})`, 5000);
  });

  await step("再生位置の線は → で 5 秒進む", async () => {
    await t.evaluate(`mto.invoke("player_toggle")`);
    await t.sleep(300);
    const before = (await playerState(t)).pos_ms;
    await t.evaluate(`document.querySelector(".sk2 .bar").focus(), true`);
    await t.press("ArrowRight");
    await t.sleep(300);
    const p = await playerState(t);
    check(p.pos_ms - before >= 3000 || p.pos_ms >= p.len_ms - 1000, "5 秒（か終わり近くまで）進む", { before, after: p.pos_ms, len: p.len_ms });
  });
}
