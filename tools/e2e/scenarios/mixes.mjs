// おすすめのまとめ（最近追加した曲など）は、押しても流さずに曲の一覧を開く。「再生」で流れる。
import path from "node:path";
import { check, freshApp, playerState, step } from "./lib.mjs";

export default async function (t) {
  await step("起動", () => freshApp(t));

  await step("まとめを押すと一覧が開き、再生は始まらない", async () => {
    check(!(await playerState(t))?.id, "起動したときは何も流れていない");
    await t.evaluate(`mto.click("最近追加した曲")`);
    await t.waitFor(`document.querySelector(".pg.alp h1")?.innerText === "最近追加した曲"`);
    const rows = await t.evaluate(`document.querySelectorAll(".pg.alp .tc .tr").length`);
    check(rows === 17, "17曲が並ぶ", rows);
    await t.sleep(500);
    check(!(await playerState(t))?.id, "押しただけでは流れない", await playerState(t));
    await t.screenshot(path.join(t.ROOT, "shots", "mix.png"));
  });

  await step("「再生」で1曲目から流れる", async () => {
    const first = await t.evaluate(`document.querySelector(".pg.alp .tc .tr .ellipsis").innerText`);
    await t.evaluate(`mto.click(".pg.alp .row2 .c-btn.primary")`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.id && p.playing)`);
    const p = await playerState(t);
    check(p.title === first, "1曲目が流れる", { first, p });
  });

  await step("シャッフルのまとめは大きなボタンがシャッフル", async () => {
    await t.evaluate(`mto.click("戻る")`);
    await t.evaluate(`mto.click("すべての曲をシャッフル")`);
    await t.waitFor(`document.querySelector(".pg.alp h1")?.innerText === "すべての曲をシャッフル"`);
    const label = await t.evaluate(`document.querySelector(".pg.alp .row2 .c-btn.primary").innerText.trim()`);
    check(label.endsWith("シャッフル"), "大きなボタンはシャッフル", label);
  });
}
