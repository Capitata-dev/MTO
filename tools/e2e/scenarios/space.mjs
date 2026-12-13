// 空きが足りない機器。同期は押せず、「空き容量が足りません」と「同期の対象を変更…」が出る。
import { check, freshApp, step } from "./lib.mjs";

export default async function (t) {
  const DEV = "TinyDAP";
  await step("起動", () => freshApp(t));

  await step("容量 1 MB の機器を登録し、すべてのアルバムにする", async () => {
    t.plug(DEV, 1024 * 1024);
    await t.waitFor(`mto.has("新しい機器を登録")`, 15000);
    await t.evaluate(`mto.choose("同期するアルバム", "すべてのアルバム")`);
    await t.evaluate(`mto.click("登録")`);
    await t.waitFor(`!mto.has("新しい機器を登録") && mto.has(".dvb")`, 15000);
  });

  await step("空きが足りないと出て、同期は押せない", async () => {
    await t.waitFor(`mto.has("空き容量が足りません")`, 15000);
    check(await t.evaluate(`mto.has("同期の対象を変更…")`), "「同期の対象を変更…」が出る");
    const songs = t.deviceFiles(DEV).filter((f) => /\.(flac|mp3)$/.test(f));
    check(songs.length === 0, "何も送らない", songs);
  });
}
