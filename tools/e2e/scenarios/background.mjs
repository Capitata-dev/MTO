// ウィンドウを閉じても、アプリは裏で動き続ける。閉じたあとに機器をつなぐと、
// 「接続したとき：同期する」の機器はウィンドウなしで同期され、Windows の通知で知らせる。
// （テストのときは通知領域のアイコンは出さない。ウィンドウを閉じたあとは画面を調べられないので、
//  機器の中身と通知の記録で確かめる。）
import fs from "node:fs";
import path from "node:path";
import { check, freshApp, registerDevice, step } from "./lib.mjs";
import { js } from "../jslit.mjs";

const DEV = "BgDAP";

export default async function (t) {
  const songs = () => t.deviceFiles(DEV).filter((f) => /\.(flac|mp3|m4a|opus|wav)$/.test(f));
  const pidAlive = (pid) => {
    try {
      process.kill(pid, 0);
      return true;
    } catch {
      return false;
    }
  };

  await step("準備：機器を登録し、すべてのアルバムを、つないだら同期する設定にして外す", async () => {
    await freshApp(t);
    await registerDevice(t, DEV);
    await t.evaluate(`(async () => {
      const s = await mto.invoke("get_settings");
      const [id, d] = Object.entries(s.devices)[0];
      await mto.invoke("update_device", { id, settings: { ...d, scope: { kind: "all" }, on_connect: "auto" } });
      return true;
    })()`);
    t.unplug(DEV);
    await t.sleep(4000);
    check(songs().length === 0, "まだ何も入っていない", songs());
  });

  await step("再生しておく", async () => {
    await t.evaluate(`mto.invoke("player_play", { album: "Hikari/夜明けの手前", ids: [], start: 0 })`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.playing)`, 5000);
  });

  let pid;
  await step("ウィンドウを閉じても、アプリは終わらない", async () => {
    pid = JSON.parse(fs.readFileSync(path.join(t.ROOT, "state.json"), "utf8")).pid;
    await t.evaluate(`mto.click(${js("[aria-label=閉じる]")})`).catch(() => undefined);
    await t.sleep(2000);
    check(pidAlive(pid), "アプリは動いている", pid);
    const hint = t.notifications().filter((n) => n[0] === "tray");
    check(hint.length === 1, "初めて閉じたときだけ、通知領域で動いていると知らせる", t.notifications());
  });

  await step("閉じたまま機器をつなぐと、同期して通知する", async () => {
    t.plug(DEV);
    const until = Date.now() + 60000;
    while (Date.now() < until && !t.notifications().some((n) => n[1].startsWith("同期完了"))) await t.sleep(500);
    const done = t.notifications().map((n) => n[1]);
    check(done.some((x) => x === `同期完了 · ${DEV}`), "同期完了の通知", done);
    check(songs().length === 17, "全曲が入る", songs().length);
  });

  await step("開き直すと、再生は一時停止している（閉じたら止める）", async () => {
    await t.reopen();
    const p = await t.evaluate(`mto.invoke("player_state")`);
    check(p?.id && !p.playing, "曲はそのままで、止まっている", p);
  });
}
