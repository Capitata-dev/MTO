// 前回の続き。アプリを終えて起動し直すと、列・曲・位置・音量・リピートが一時停止のまま戻り、「再生」でその位置から鳴る。
import { js } from "../jslit.mjs";
import { check, freshApp, playerState, step } from "./lib.mjs";

const ALBUM = "Hikari/夜明けの手前";

export default async function (t) {
  await step("アルバムの2曲目を途中まで聴き、音量とリピートを変える", async () => {
    await freshApp(t);
    await t.evaluate(`mto.invoke("player_play", { album: ${js(ALBUM)}, ids: [], start: 1 }).then(() => true)`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.title === "白い朝" && p.playing)`, 5000);
    await t.evaluate(`mto.invoke("player_toggle").then(() => mto.invoke("player_seek", { ms: 3000 })).then(() => mto.invoke("player_set_volume", { volume: 0.4 })).then(() => mto.invoke("player_set_repeat", { repeat: "all" })).then(() => true)`);
    // 5 秒ごとに書くので、書き終わるまで待つ。
    await t.sleep(6500);
  });

  await step("起動し直すと、一時停止のまま同じ曲・位置・音量で戻る", async () => {
    t.stop();
    await t.start();
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.title === "白い朝")`, 30000);
    const p = await playerState(t);
    check(!p.playing, "一時停止のまま", p);
    check(p.pos_ms >= 2500 && p.pos_ms <= 3500, "位置（3 秒前後）", p.pos_ms);
    check(Math.abs(p.volume - 0.4) < 0.01, "音量", p.volume);
    check(p.repeat === "all", "リピート", p.repeat);
    const q = await t.evaluate(`mto.invoke("player_queue")`);
    check(q.items.length === 4, "列の4曲", q.items.map((i) => i.title));
    await t.waitFor(`document.querySelector(".pb .sg .t")?.innerText === "白い朝"`, 5000);
  });

  await step("「再生」でその位置から鳴る", async () => {
    await t.evaluate(`mto.invoke("player_toggle").then(() => true)`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.playing)`, 5000);
    const p = await playerState(t);
    check(p.title === "白い朝" && p.pos_ms >= 2500, "続きから", p);
    await t.evaluate(`mto.invoke("player_stop").then(() => true)`);
  });
}
