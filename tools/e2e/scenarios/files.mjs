// ファイルの出し入れ。エクスプローラーから落とした曲・フォルダーをライブラリにコピーし、
// 右クリックの「削除…」で、確認のあとごみ箱へ移す（試験では target/e2e/trash へ移る）。鳴らしている曲は止まる。
import fs from "node:fs";
import path from "node:path";
import { check, freshApp, step } from "./lib.mjs";

const ALBUM = "Drop Band/Outside";

export default async function (t) {
  const outside = path.join(t.ROOT, "outside");
  const trash = path.join(t.ROOT, "trash");
  const added = path.join(t.LIBRARY, "Outside");
  const loose = path.join(t.LIBRARY, "Solo", "Single");
  const albums = () => t.evaluate(`mto.invoke("load_library", { force: false }).then((l) => l.albums.map((a) => a.key))`);
  try {
    await step("ライブラリの外にアルバムと 1 曲を用意して、起動", async () => {
      fs.rmSync(outside, { recursive: true, force: true });
      fs.rmSync(trash, { recursive: true, force: true });
      t.makeSongs([{ artist: "Drop Band", album: "Outside", cover: "teal", tracks: ["One", "Two", "Three"] }], outside);
      t.makeSongs([{ artist: "Solo", album: "Single", tracks: ["Alone"] }], path.join(outside, "loose"));
      await freshApp(t);
    });

    await step("フォルダーと 1 曲を落とすと、ライブラリにコピーされる", async () => {
      const folder = path.join(outside, "Drop Band", "Outside");
      const song = fs.readdirSync(path.join(outside, "loose", "Solo", "Single")).find((f) => f.endsWith(".flac"));
      const r = await t.evaluate(`mto.invoke("import_dropped", { paths: ${JSON.stringify([folder, path.join(outside, "loose", "Solo", "Single", song)])} })`);
      check(r.added === 4 && r.already === 0, "4 曲を追加", r);
      check(fs.readdirSync(added).filter((f) => f.endsWith(".flac")).length === 3, "フォルダーはそのままの名前で", fs.readdirSync(added));
      check(fs.existsSync(path.join(loose, song)), "1 曲はアーティスト/アルバムのフォルダーへ", loose);
      check(fs.existsSync(folder), "元のファイルは残る");
      const keys = await albums();
      check(keys.includes(ALBUM) && keys.includes("Solo/Single"), "ライブラリに出る", keys);
      // もう一度落としても、同じ曲は増えない。
      const again = await t.evaluate(`mto.invoke("import_dropped", { paths: ${JSON.stringify([folder])} })`);
      check(again.added === 0 && again.already === 3, "同じ曲は増えない", again);
    });

    await step("鳴らしているアルバムを右クリックの「削除…」から削除すると、確認のあとごみ箱へ移り、再生は止まる", async () => {
      // 画面はふだん受け皿（DropZone）から読み直す。ここでは命令を直接呼んだので、開き直して読ませる。
      await t.evaluate("location.reload(), true");
      await t.sleep(1000);
      await t.waitFor(`!!document.querySelector('[data-album="${ALBUM}"]')`, 15000);
      await t.evaluate(`mto.invoke("player_play", { album: ${JSON.stringify(ALBUM)}, ids: [], start: 0 }).then(() => true)`);
      await t.waitFor(`mto.invoke("player_state").then((p) => p?.album_key === ${JSON.stringify(ALBUM)} && p.playing)`, 5000);
      await t.rightClick(`[data-album="${ALBUM}"]`);
      await t.waitFor(`mto.has("[role=menu]")`, 3000);
      await t.evaluate(`[...document.querySelectorAll("[role=menuitem]")].find((x) => x.innerText.trim().startsWith("削除…")).click()`);
      await t.waitFor(`!!document.querySelector(".c-pop.ng")`);
      const text = await t.evaluate(`document.querySelector(".c-pop.ng").innerText`);
      check(text.includes("ごみ箱"), "ごみ箱へ移すと書いてある", text);
      // キャンセルでは何も消えない。
      await t.evaluate(`[...document.querySelectorAll(".c-pop.ng button")].find((b) => b.textContent === "キャンセル").click()`);
      await t.waitFor(`!document.querySelector(".c-pop")`);
      check(fs.existsSync(added), "キャンセルでは残る");
      await t.rightClick(`[data-album="${ALBUM}"]`);
      await t.waitFor(`mto.has("[role=menu]")`, 3000);
      await t.evaluate(`[...document.querySelectorAll("[role=menuitem]")].find((x) => x.innerText.trim().startsWith("削除…")).click()`);
      await t.waitFor(`!!document.querySelector(".c-pop.ng")`);
      await t.evaluate(`[...document.querySelectorAll(".c-pop.ng button")].find((b) => b.textContent === "削除").click()`);
      await t.waitFor(`!document.querySelector(".c-pop") && !document.querySelector('[data-album="${ALBUM}"]')`, 15000);
      check(!fs.existsSync(added), "ライブラリのフォルダーごと移る", fs.existsSync(added) && fs.readdirSync(added));
      const binned = fs.readdirSync(trash);
      check(binned.some((f) => f.endsWith("Outside")), "ごみ箱（試験の trash）にある", binned);
      const p = await t.evaluate(`mto.invoke("player_state")`);
      check(!p?.playing, "再生は止まる", p);
      check(!(await albums()).includes(ALBUM), "ライブラリから消える");
    });
  } finally {
    fs.rmSync(added, { recursive: true, force: true });
    fs.rmSync(path.join(t.LIBRARY, "Solo"), { recursive: true, force: true });
    fs.rmSync(outside, { recursive: true, force: true });
    fs.rmSync(trash, { recursive: true, force: true });
  }
}
