// 機器の設定の「同期するアルバム」。すべてにすると全曲が入り、ドラッグしたアルバムに戻しても消えない。
import { check, freshApp, registerDevice, step } from "./lib.mjs";
import { js } from "../jslit.mjs";

const songs = (t, dev) => t.deviceFiles(dev).filter((f) => /\.(flac|mp3|m4a|opus|wav)$/.test(f));

async function setScope(t, label) {
  await t.evaluate(`mto.click("機器の設定")`);
  await t.waitFor(`mto.has("同期するアルバム")`);
  await t.evaluate(`mto.choose("同期するアルバム", ${js(label)})`);
  await t.evaluate(`mto.click("保存")`);
  await t.waitFor(`!mto.has("同期するアルバム")`);
}

async function sync(t) {
  await t.waitFor(`mto.has("同期") && !mto.find("同期").disabled`, 10000);
  await t.evaluate(`mto.click("同期")`);
  await t.waitFor(`mto.has("同期完了")`, 120000);
}

export default async function (t) {
  const DEV = "AllDAP";
  await step("起動して機器を登録", async () => {
    await freshApp(t);
    await registerDevice(t, DEV);
  });

  await step("すべてのアルバムにして同期すると全曲が入る", async () => {
    await setScope(t, "すべてのアルバム");
    await sync(t);
    const s = songs(t, DEV);
    check(s.length === 17, "17曲", s);
  });

  await step("ドラッグしたアルバムに戻しても、機器の曲は消えない", async () => {
    await setScope(t, "ドラッグして追加したアルバム");
    const scope = await t.evaluate(`Object.values((await mto.invoke("get_settings")).devices)[0].scope`);
    check(scope.kind === "albums" && scope.albums.length === 5, "機器に入っている5枚が対象に残る", scope);
    await t.sleep(1000);
    const disabled = await t.evaluate(`mto.has("同期") ? mto.find("同期").disabled : true`);
    check(disabled, "同期するものがない（消す予定もない）", disabled);
    check(songs(t, DEV).length === 17, "17曲のまま");
  });
}
