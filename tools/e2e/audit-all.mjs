// 画面を順にたどって、押せる部品を点検する。node tools/e2e/mto.mjs run tools/e2e/audit-all.mjs
import { audit, hoverCheck, summarize, tabWalk } from "./audit.mjs";
import { freshApp } from "./scenarios/lib.mjs";

export default async function (t) {
  const go = async (name, f) => {
    try {
      await f();
      await t.sleep(700); // 動きが落ち着くまで
      await audit(t, name);
    } catch (e) {
      console.log(`  ${name}: たどれませんでした — ${e.message.split("\n")[0]}`);
    }
  };
  const home = async () => {
    for (let i = 0; i < 5 && !(await t.evaluate(`mto.has("おすすめ")`)); i++) {
      await t.evaluate(`mto.key("Escape"), true`);
      await t.evaluate(`(mto.has("戻る") && mto.click("戻る"), true)`);
      await t.sleep(500);
    }
    await t.waitFor(`mto.has("おすすめ")`);
  };

  await freshApp(t);
  await go("01-home-nodevice", async () => {});
  await tabWalk(t, "01-home-nodevice");

  // 機器を登録（登録の画面も点検）。
  t.plug("AuditDAP");
  await go("02-register", () => t.waitFor(`mto.has("新しい機器を登録")`, 15000));
  await t.evaluate(`mto.click("登録")`);
  await t.waitFor(`mto.has(".dvb")`, 15000);
  await t.drag(`[data-album="Hikari/夜明けの手前"]`, ".dvb");
  await t.sleep(800);
  await go("03-home-device-review", async () => {});
  await t.evaluate(`mto.click("同期")`);
  await t.waitFor(`mto.has("同期完了")`, 60000);
  await go("04-home-sync-done", async () => {});
  await tabWalk(t, "04-home-sync-done");
  await hoverCheck(t, "04-home-sync-done");

  await go("05-album", async () => {
    await t.evaluate(`mto.click('[data-album="Northwind/Harbor Lights"]')`);
    await t.waitFor(`document.querySelector(".pg.alp h1")?.innerText === "Harbor Lights"`);
  });
  await tabWalk(t, "05-album");
  await hoverCheck(t, "05-album");
  await go("06-artist", async () => {
    await t.evaluate(`mto.click(".pg.alp .art")`);
    await t.sleep(800);
  });
  await home();
  await go("07-mix", async () => {
    await t.evaluate(`mto.click("最近追加した曲")`);
    await t.waitFor(`document.querySelector(".pg.alp h1")?.innerText === "最近追加した曲"`);
  });
  await go("08-playbar-playing", async () => {
    await t.evaluate(`mto.click(".pg.alp .row2 .c-btn.primary")`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.playing)`);
  });
  await go("09-nowplaying", async () => {
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await t.sleep(800);
  });
  // 曲が進むと再生待ちの行がずれるので、止めてから触る。
  await t.evaluate(`mto.invoke("player_state").then((p) => p?.playing ? mto.invoke("player_toggle") : null).then(() => true)`);
  await t.sleep(300);
  await hoverCheck(t, "09-nowplaying");
  await t.evaluate(`mto.invoke("player_toggle").then(() => true)`);
  await go("10-queue", async () => {
    await t.evaluate(`mto.click("再生待ち")`);
    await t.sleep(600);
  });
  await home();
  await go("11-search", async () => {
    await t.evaluate(`mto.type('input[type=search], .search input', "Harbor")`);
    await t.sleep(800);
  });
  await t.evaluate(`mto.type('input[type=search], .search input', "")`).catch(() => {});
  await home();
  await go("12-context-menu", async () => {
    await t.rightClick('[data-album="Mio/Hi-Res Sketches"]');
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
  });
  await t.evaluate(`mto.key("Escape"), true`);
  await go("13-device-settings", async () => {
    await t.evaluate(`mto.click("機器の設定")`);
    await t.waitFor(`mto.has("同期するアルバム")`);
  });
  await t.evaluate(`mto.click("キャンセル")`).catch(() => {});
  await go("14-settings", async () => {
    await t.evaluate(`mto.click("設定")`);
    await t.sleep(800);
  });
  await tabWalk(t, "14-settings");
  await hoverCheck(t, "14-settings");
  await go("15-settings-playback", async () => {
    await t.evaluate(`mto.click("再生")`);
    await t.sleep(500);
  });
  await home();
  await go("16-playlist-new", async () => {
    await t.evaluate(`mto.click("新しいプレイリスト")`);
    await t.sleep(600);
  });
  console.log(summarize(t.ROOT));
}
