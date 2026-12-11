// 検索と、名前からアーティストの画面へ移ること。
// 1 検索は曲名・アーティスト・アルバム・作曲者・ジャンル・年のどこかに合えば出る。言葉を空白で区切ると、どれにも合う物だけ。
// 2 全角・半角、ひらがな・カタカナの違いは気にしない。
// 3 作曲者や feat. の相手（自分のアルバムがない人）も、アーティストとして出て、押すとその人の曲が並ぶ。
// 4 まとめ・プレイリストの曲の行のアーティスト名を、本物のマウスで押すと、その人の画面へ移る。
import { check, freshApp, step } from "./lib.mjs";

export default async function (t) {
  const search = async (q) => {
    await t.evaluate(`mto.type("ライブラリを検索", ${JSON.stringify(q)})`);
    await t.sleep(300);
    return t.evaluate(`[...document.querySelectorAll(".sr .row")].map((r) => (r.classList.contains("ar1") ? "人:" : "") + r.querySelector(".tt").innerText)`);
  };
  const clear = () => t.evaluate(`mto.type("ライブラリを検索", "")`);
  const realClick = async (sel) => {
    const p = await t.evaluate(`mto.center(${JSON.stringify(sel)})`);
    await t.mouse("mouseMoved", p.x, p.y);
    await t.mouse("mousePressed", p.x, p.y, 1);
    await t.mouse("mouseReleased", p.x, p.y, 0);
  };
  const artistPage = () => t.evaluate(`document.querySelector(".body .nm3")?.innerText ?? null`);

  await step("起動", async () => {
    await freshApp(t);
  });

  await step("アルバム名でアルバムが出て、押すと開く", async () => {
    const r = await search("harbor");
    check(r.includes("Harbor Lights"), "アルバム Harbor Lights が候補にある", r);
    await realClick(".sr .row:not(.ar1)");
    await t.waitFor(`document.querySelector(".pg.alp h1")?.innerText === "Harbor Lights"`, 5000);
    await clear();
  });

  await step("作曲者の名前で、その人と曲が出る", async () => {
    const r = await search("kenji");
    check(r[0] === "人:Kenji Aoyama", "作曲者がアーティストとして先頭に出る", r);
    check(["Paper Planes", "Low Tide"].every((x) => r.includes(x)), "作曲した曲も出る", r);
    await realClick(".sr .ar1");
    await t.waitFor(`document.querySelector(".body .nm3")?.innerText === "Kenji Aoyama"`, 5000);
    const rows = await t.evaluate(`[...document.querySelectorAll(".body .atr .ellipsis")].map((x) => x.innerText)`);
    check(rows.length === 3, "その人の画面に、作曲した 3 曲が並ぶ（アルバムがなくても空にならない）", rows);
    await clear();
  });

  await step("feat. の相手（アルバムを持たない人）も見つかり、画面に曲が並ぶ", async () => {
    const r = await search("sora");
    check(r.includes("人:Sora"), "Sora が出る", r);
    await realClick(".sr .ar1");
    await t.waitFor(`document.querySelector(".body .nm3")?.innerText === "Sora"`, 5000);
    const rows = await t.evaluate(`[...document.querySelectorAll(".body .atr .ellipsis")].map((x) => x.innerText)`);
    check(rows.length === 1 && rows[0] === "Low Tide", "Low Tide が並ぶ", rows);
    await clear();
  });

  await step("ひらがな・カタカナ、全角・半角の違いを気にしない", async () => {
    const r1 = await search("ハジマリ");
    check(r1.includes("はじまりの音"), "カタカナでひらがなの曲名が出る", r1);
    const r2 = await search("ＨＩＫＡＲＩ");
    check(r2.includes("人:Hikari"), "全角でも出る", r2);
    await clear();
  });

  await step("言葉を空白で区切ると、どれにも合う物だけ", async () => {
    const r = await search("hikari 白い");
    check(r.length === 1 && r[0] === "白い朝", "白い朝だけ", r);
    const g = await search("2019");
    check(g.includes("Harbor Lights") && g.includes("Paper Planes"), "年でも出る", g);
    await clear();
  });

  await step("まとめの曲の行のアーティスト名を押すと、その人の画面へ", async () => {
    await t.evaluate("location.reload(), true");
    await t.sleep(1000);
    await t.waitFor(`mto.has("夜明けの手前")`, 30000);
    await t.evaluate(`mto.click('.body [data-card="mix:最近追加した曲"]')`);
    await t.waitFor(`document.querySelectorAll(".pg.alp .tr .lnk").length > 3`, 5000);
    await t.sleep(700);
    await t.evaluate(`[...document.querySelectorAll(".pg.alp .tr .lnk")].find((b) => b.innerText === "Sora").scrollIntoView({ block: "center" })`);
    await t.sleep(300);
    const sel = `.pg.alp .tr .lnk[data-x="sora"]`;
    await t.evaluate(`[...document.querySelectorAll(".pg.alp .tr .lnk")].find((b) => b.innerText === "Sora").dataset.x = "sora"`);
    await realClick(sel);
    await t.waitFor(`document.querySelector(".body .nm3")?.innerText === "Sora"`, 5000);
  });

  await step("プレイリストの曲の行のアーティスト名を押しても、その人の画面へ", async () => {
    await t.evaluate(`mto.invoke("playlist_create", { name: "テスト", ids: [] })`);
    const songs = await t.evaluate(`mto.invoke("library_songs").then((p) => p.songs.filter((s) => s.album === "Harbor Lights").map((s) => s.id))`);
    const pl = await t.evaluate(`mto.invoke("playlists_list").then((l) => l.find((x) => x.name === "テスト").id)`);
    await t.evaluate(`mto.invoke("playlist_set_tracks", { id: ${JSON.stringify(pl)}, ids: ${JSON.stringify(songs)} })`);
    await t.evaluate("location.reload(), true");
    await t.sleep(1000);
    await t.waitFor(`mto.has("夜明けの手前")`, 30000);
    await t.evaluate(`mto.click('.body [data-card="playlist:${pl}"]')`);
    await t.waitFor(`document.querySelectorAll(".pg.alp .tr .lnk").length >= 3`, 5000);
    await t.sleep(700);
    await t.evaluate(`[...document.querySelectorAll(".pg.alp .tr .lnk")].find((b) => b.innerText === "Northwind").dataset.x = "nw"`);
    await realClick(`.pg.alp .tr .lnk[data-x="nw"]`);
    await t.waitFor(`document.querySelector(".body .nm3")?.innerText === "Northwind"`, 5000);
  });
}
