// 初めて機器をつないでから同期し、外すまで。
// 1. ライブラリを選ぶ → アルバムが並ぶ
// 2. 機器をつなぐ → 登録の画面 → 登録（中身は空から始まる）
// 3. アルバムを機器の欄へドラッグ → 同期 → 100% で終わり、機器に曲が入る
// 4. 機器を外す → 機器の欄が閉じる
import path from "node:path";
import { check, step } from "./lib.mjs";
import { js } from "../jslit.mjs";

export default async function (t) {
  const DEV = "TestDAP";
  await step("新しく起動", async () => {
    t.reset();
    await t.start({ fresh: true });
  });

  await step("ライブラリを選ぶ", async () => {
    await t.evaluate(`mto.invoke("set_library", { path: ${js(t.LIBRARY)} })`);
    await t.evaluate("location.reload(), true");
    await t.sleep(1000);
    await t.waitFor(`mto.has("夜明けの手前")`, 30000);
  });

  await step("機器をつなぐと登録の画面が出る", async () => {
    t.plug(DEV);
    await t.waitFor(`mto.has("新しい機器を登録")`, 15000);
    await t.screenshot(path.join(t.ROOT, "shots", "register.png"));
    await t.evaluate(`mto.click("登録")`);
    await t.waitFor(`!mto.has("新しい機器を登録")`);
    const files = t.deviceFiles(DEV);
    check(files.some((f) => f.startsWith(".mto/")), "機器に目印（.mto）が書かれる", files);
    check(!files.some((f) => /\.(flac|mp3)$/.test(f)), "登録しただけでは曲を送らない", files);
  });

  await step("アルバムをドラッグして同期", async () => {
    await t.waitFor(`mto.has(".dvb")`, 15000);
    await t.drag(`[data-album="Hikari/夜明けの手前"]`, ".dvb");
    await t.sleep(500);
    await t.waitFor(`mto.has("同期") && !mto.find("同期").disabled`, 10000);
    await t.evaluate(`mto.click("同期")`);
    // 同期中の割合を集める（「同期完了」が出たら終わり）。
    const seen = [];
    const end = Date.now() + 60000;
    while (Date.now() < end) {
      const s = await t.evaluate(`({ pct: mto.has("同期中") ? document.querySelector(".n-hero")?.innerText ?? null : null, done: mto.has("同期完了") })`);
      if (s.pct) seen.push(Number(s.pct));
      if (s.done) break;
      await t.sleep(100);
    }
    check(await t.evaluate(`mto.has("同期完了")`), "同期完了が出る");
    await t.screenshot(path.join(t.ROOT, "shots", "after-sync.png"));
    const songs = t.deviceFiles(DEV).filter((f) => /\.(flac|mp3|m4a|opus)$/.test(f));
    check(songs.length === 4, "1枚目のアルバム（4曲）が機器に入る", songs);
    check(seen.every((v, i) => i === 0 || v >= seen[i - 1]), "割合は戻らない", seen);
    check(!seen.some((v) => v >= 100) || seen.indexOf(100) === seen.length - 1 || seen.slice(seen.indexOf(100)).every((v) => v === 100), "100% になるのは最後だけ", seen);
  });

  await step("機器を外すと欄が閉じる", async () => {
    t.unplug(DEV);
    await t.waitFor(`!mto.has(".dvb")`, 15000);
  });

  await step("同期の結果を残したまま設定を開き、同期するものがない機器をつなぎ直しても、機器の欄が出る", async () => {
    await t.evaluate(`mto.click("設定")`);
    await t.waitFor(`!mto.has(".dvb")`);
    t.plug(DEV);
    await t.waitFor(`mto.has(".dvb")`, 15000);
    check(await t.evaluate(`!mto.has("新しい機器を登録")`), "登録済みなので登録の画面は出ない");
    t.unplug(DEV);
    await t.waitFor(`!mto.has(".dvb")`, 15000);
  });

  console.log("通知:", t.notifications().map((n) => n[1]).join(" / ") || "なし");
}
