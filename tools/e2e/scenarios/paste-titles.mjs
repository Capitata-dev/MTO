// 曲名の貼り付け。アルバムの情報の「曲名を貼り付け」に、番号や長さの付いた一覧を貼ると、曲名だけを取り出して
// 並び順に当てはめる。曲数が合わないと適用できない。適用するとタグを書き、ファイルを標準の並べ方へ移す。
import { js } from "../jslit.mjs";
import fs from "node:fs";
import path from "node:path";
import { check, freshApp, step } from "./lib.mjs";

const ALBUM = "Old Tapes/Cassette Days";

export default async function (t) {
  const type = (text) =>
    t.evaluate(`(() => { const ta = document.querySelector("textarea.pta"); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(ta, ${js(text)}); ta.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
  const applyBtn = `[...document.querySelectorAll(".c-dialog button, [role=dialog] button")].find((b) => b.textContent === "適用")`;

  await step("アルバムの情報から「曲名を貼り付け」を開く", async () => {
    await freshApp(t);
    await t.rightClick(`[data-album="${ALBUM}"]`);
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    await t.evaluate(`[...document.querySelectorAll("[role=menuitem]")].find((x) => x.innerText.trim().startsWith("アルバムの情報")).click()`);
    await t.waitFor(`[...document.querySelectorAll("button")].some((b) => b.textContent === "曲名を貼り付け")`, 5000);
    await t.evaluate(`[...document.querySelectorAll("button")].find((b) => b.textContent === "曲名を貼り付け").click()`);
    await t.waitFor(`!!document.querySelector("textarea.pta")`, 5000);
  });

  await step("曲数が合わないと適用できない", async () => {
    await type("1. Rewind\n2. Fast Forward\n3. Eject");
    await t.waitFor(`document.body.innerText.includes("曲数が合いません")`, 5000);
    check(await t.evaluate(`${applyBtn}.disabled`), "適用は押せない");
  });

  await step("番号と長さの付いた一覧を貼ると、曲名だけが並び、移す先が出る", async () => {
    await type("Side A\n\n1. Rewind (3:01)\n2. “Fast Forward” – 2:58");
    await t.waitFor(`!document.body.innerText.includes("曲数が合いません") && document.body.innerText.includes("移動先")`, 5000);
    const map = await t.evaluate(`[...document.querySelectorAll(".map .t")].map((x) => x.innerText)`);
    check(JSON.stringify(map) === JSON.stringify(["Rewind", "Fast Forward"]), "取り出した曲名", map);
    check(!(await t.evaluate(`${applyBtn}.disabled`)), "適用を押せる");
  });

  await step("適用すると、タグとファイル名が変わる", async () => {
    await t.evaluate(`${applyBtn}.click()`);
    await t.waitFor(`!document.querySelector("textarea.pta")`, 15000);
    const dir = path.join(t.LIBRARY, "Old Tapes", "Cassette Days");
    const files = fs.readdirSync(dir).filter((f) => f.endsWith(".mp3")).sort();
    check(JSON.stringify(files) === JSON.stringify(["01 Rewind.mp3", "02 Fast Forward.mp3"]), "ファイル名", files);
    const titles = await t.evaluate(`mto.invoke("load_library", { force: true }).then(() => mto.invoke("library_songs")).then((p) => p.songs.filter((s) => s.album === "Cassette Days").map((s) => s.title).sort())`);
    check(JSON.stringify(titles) === JSON.stringify(["Fast Forward", "Rewind"]), "タグの曲名", titles);
  });
}
