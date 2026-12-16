// 登録を解除した機器をつなぎ直す。解除は警告の形で確かめ、つなぎ直すと入っているアルバムを引き継ぐ（曲は消えない）。
import { check, freshApp, registerDevice, step } from "./lib.mjs";

const songs = (t, dev) => t.deviceFiles(dev).filter((f) => /\.(flac|mp3|m4a|opus|wav)$/.test(f));

export default async function (t) {
  const DEV = "BackDAP";
  await step("起動して登録し、すべてのアルバムを同期", async () => {
    await freshApp(t);
    await registerDevice(t, DEV);
    await t.evaluate(`mto.click("機器の設定")`);
    await t.waitFor(`mto.has("同期するアルバム")`);
    await t.evaluate(`mto.choose("同期するアルバム", "すべてのアルバム")`);
    await t.evaluate(`mto.click("保存")`);
    await t.waitFor(`!mto.has("同期するアルバム")`);
    await t.waitFor(`mto.has("同期") && !mto.find("同期").disabled`, 10000);
    await t.evaluate(`mto.click("同期")`);
    await t.waitFor(`mto.has("同期完了")`, 120000);
    check(songs(t, DEV).length === 17, "17曲");
  });

  await step("登録の解除は、キャンセル付きの警告で確かめる", async () => {
    await t.rightClick(".dvb");
    await t.waitFor(`mto.has("登録を解除…")`);
    await t.evaluate(`mto.click("登録を解除…")`);
    await t.waitFor(`!!document.querySelector(".c-pop.ng")`);
    const text = await t.evaluate(`document.querySelector(".c-pop.ng").innerText`);
    check(text.includes("元に戻せません") && text.includes("キャンセル"), "警告とキャンセル", text);
    await t.evaluate(`mto.click("キャンセル")`);
    await t.waitFor(`!document.querySelector(".c-pop")`);
    const n = await t.evaluate(`Object.keys((await mto.invoke("get_settings")).devices).length`);
    check(n === 1, "キャンセルでは解除しない", n);
    await t.rightClick(".dvb");
    await t.waitFor(`mto.has("登録を解除…")`);
    await t.evaluate(`mto.click("登録を解除…")`);
    await t.waitFor(`!!document.querySelector(".c-pop.ng")`);
    await t.evaluate(`[...document.querySelectorAll(".c-pop.ng button")].find((b) => b.textContent === "登録を解除").click()`);
    await t.waitFor(`!document.querySelector(".c-pop")`);
  });

  await step("つなぎ直して登録すると、入っているアルバムを引き継ぎ、何も削除しない", async () => {
    t.unplug(DEV);
    await t.sleep(4000);
    await registerDevice(t, DEV);
    const dev = await t.evaluate(`Object.values((await mto.invoke("get_settings")).devices)[0]`);
    check(dev.scope.kind === "albums" && dev.scope.albums.length === 5, "5枚を引き継ぐ", dev.scope);
    await t.sleep(1500);
    const disabled = await t.evaluate(`mto.has("同期") ? mto.find("同期").disabled : true`);
    check(disabled, "同期するものがない（削除の予定もない）", disabled);
    check(songs(t, DEV).length === 17, "17曲のまま");
  });
}
