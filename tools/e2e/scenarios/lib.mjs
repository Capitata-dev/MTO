// シナリオの手助け。step は段階の名前を出して時間を測り、check は条件を確かめる（外れたら止める）。
import { js } from "../jslit.mjs";
export async function step(name, f) {
  const t0 = Date.now();
  process.stdout.write(`- ${name} … `);
  try {
    await f();
    console.log(`ok (${((Date.now() - t0) / 1000).toFixed(1)} s)`);
  } catch (e) {
    console.log("失敗");
    throw e;
  }
}

export function check(ok, what, detail) {
  if (!ok) throw new Error(`${what}: 違いました${detail === undefined ? "" : `\n${js(detail, null, 2)}`}`);
}

/** 新しく起動し、テスト用のライブラリを選んで、アルバムが並ぶまで待つ。 */
export async function freshApp(t) {
  t.reset();
  await t.start({ fresh: true });
  await t.evaluate(`mto.invoke("set_library", { path: ${js(t.LIBRARY)} })`);
  await t.evaluate("location.reload(), true");
  await t.sleep(1000);
  await t.waitFor(`mto.has("夜明けの手前")`, 30000);
}

/** 機器をつないで登録し、機器の欄が出るまで待つ。 */
export async function registerDevice(t, name) {
  t.plug(name);
  await t.waitFor(`mto.has("新しい機器を登録")`, 15000);
  await t.evaluate(`mto.click("登録")`);
  await t.waitFor(`!mto.has("新しい機器を登録") && mto.has(".dvb")`, 15000);
}

/** 再生の状態。何も流していないときは id が null。 */
export const playerState = (t) => t.evaluate(`mto.invoke("player_state")`);
