// 再生まわり。下のバーの操作、行のダブルクリック・Enter、「次に再生」、アルバムからプレイリストを作る、
// プレイリストの再生と外す、右クリックの「再生」。どれも画面は変えない（画面の移り方の板の 2）。
import { check, freshApp, playerState, step } from "./lib.mjs";

const ALBUM = "Hikari/夜明けの手前";
const TRACKS = ["はじまりの音", "白い朝", "遠回り", "灯り"];

export default async function (t) {
  const title = async () => (await playerState(t))?.title;
  const waitTitle = (want, ms = 5000) => t.waitFor(`mto.invoke("player_state").then((p) => p?.title === ${JSON.stringify(want)})`, ms);
  const waitPlaying = (on) => t.waitFor(`mto.invoke("player_state").then((p) => !!p?.playing === ${on})`, 5000);
  const barBtn = (label) => `[...document.querySelectorAll(".pb button")].find((x) => x.getAttribute("aria-label") === ${JSON.stringify(label)})`;
  // 下のバーの表示は再生の状態を少し遅れて映すので、ボタンが出るまで待ってから押す。
  const bar = async (label) => { await t.waitFor(`!!${barBtn(label)}`, 3000).catch(() => {}); return t.evaluate(`(() => { const b = [...document.querySelectorAll(".pb button")].find((x) => x.getAttribute("aria-label") === ${JSON.stringify(label)}); if (!b) throw new Error("下のバーに見つかりません: " + ${JSON.stringify(label)}); b.click(); return true; })()`); };
  const onAlbum = () => t.evaluate(`document.querySelector(".pg.alp h1")?.innerText`);
  // 曲は 6 秒しかないので、確かめる間は止めておく。
  const hold = () => t.evaluate(`mto.invoke("player_state").then((p) => p?.playing ? mto.invoke("player_toggle") : p)`);

  await step("起動してアルバムを開く", async () => {
    await freshApp(t);
    await t.evaluate(`mto.click('[data-album="${ALBUM}"] .a1')`);
    await t.waitFor(`document.querySelector(".pg.alp .row2 .c-btn.primary")?.disabled === false`, 5000);
    await t.sleep(500);
  });

  await step("「再生」で 1 曲目から流れ、下のバーに出る。画面はアルバムのまま", async () => {
    await t.evaluate(`mto.click(".pg.alp .row2 .c-btn.primary")`);
    await waitTitle(TRACKS[0]);
    await waitPlaying(true);
    const shown = await t.evaluate(`document.querySelector(".pb .sg .t")?.innerText`);
    check(shown === TRACKS[0], "下のバーに曲名", shown);
    check((await onAlbum()) === "夜明けの手前", "アルバムの画面のまま", await onAlbum());
  });

  await step("下のバー：一時停止と再生", async () => {
    await bar("一時停止");
    await waitPlaying(false);
    await bar("再生");
    await waitPlaying(true);
    await hold();
  });

  await step("下のバー：次の曲・前の曲", async () => {
    await bar("次の曲");
    await waitTitle(TRACKS[1]);
    await bar("前の曲");
    await waitTitle(TRACKS[0]);
    await hold();
  });

  await step("下のバー：シャッフルとリピートが切り替わる", async () => {
    await bar("シャッフル");
    await t.waitFor(`mto.invoke("player_state").then((p) => p.shuffle === true)`, 3000);
    await bar("シャッフル");
    await t.waitFor(`mto.invoke("player_state").then((p) => p.shuffle === false)`, 3000);
    const seen = [];
    for (const label of ["リピート：オフ", "リピート：すべて", "リピート：1曲"]) {
      await bar(label);
      await t.sleep(150);
      seen.push((await playerState(t)).repeat);
    }
    check(JSON.stringify(seen) === JSON.stringify(["all", "one", "off"]), "オフ → すべて → 1曲 → オフ", seen);
  });

  await step("曲の行：ダブルクリックと Enter でその曲から", async () => {
    await t.doubleClick(".pg.alp .tc .tr:nth-of-type(3)");
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.title === ${JSON.stringify(TRACKS[2])} || p?.title === ${JSON.stringify(TRACKS[1])})`, 5000);
    const got = await title();
    const rows = await t.evaluate(`[...document.querySelectorAll(".pg.alp .tc .tr")].map((r) => r.innerText.split("\\n").find((x) => x && isNaN(+x)))`);
    const want = rows[2];
    check(got === want, "3 行目の曲", { got, want, rows });
    await hold();
    await t.evaluate(`(() => { const r = document.querySelectorAll(".pg.alp .tc .tr")[3]; r.focus(); return true; })()`);
    await t.press("Enter");
    await waitTitle(rows[3]);
    await hold();
    check((await onAlbum()) === "夜明けの手前", "画面はアルバムのまま", await onAlbum());
  });

  await step("右クリックの「次に再生」で、今の曲の次に入る", async () => {
    const want = await t.evaluate(`document.querySelectorAll(".pg.alp .tc .tr")[0].innerText.split("\\n").find((x) => x && isNaN(+x))`);
    await t.rightClick(".pg.alp .tc .tr");
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    await t.evaluate(`mto.click("次に再生")`);
    await t.sleep(300);
    const q = await t.evaluate(`mto.invoke("player_queue")`);
    const next = q.items[(q.current ?? -1) + 1];
    check(next?.title === want, "次の曲", { want, next: next?.title, current: q.current });
  });

  await step("「プレイリストに追加」→「新しいプレイリスト…」で、アルバムの曲が入ったプレイリストができる", async () => {
    await t.evaluate(`mto.click("プレイリストに追加")`);
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    await t.evaluate(`mto.click("新しいプレイリスト…")`);
    await t.waitFor(`!!document.querySelector(".name-edit input")`, 5000);
    const name = await t.evaluate(`document.querySelector(".name-edit input").value`);
    check(name === "夜明けの手前", "名前はアルバム名", name);
    await t.press("Escape");
    await t.waitFor(`document.querySelectorAll(".pg .tr.pl").length === 4`, 5000);
    await t.sleep(400);
  });

  await step("プレイリストで再生、Delete で 1 曲外す、戻るとアルバム", async () => {
    await t.doubleClick(".pg .tr.pl:nth-of-type(2)");
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.playing)`, 5000);
    await hold();
    await t.evaluate(`document.querySelectorAll(".pg .tr.pl")[3].focus(), true`);
    await t.press("Delete");
    await t.waitFor(`document.querySelectorAll(".pg .tr.pl").length === 3`, 5000);
    await t.evaluate(`mto.click("戻る")`);
    await t.waitFor(`document.querySelector(".pg.alp h1")?.innerText === "夜明けの手前"`, 5000);
    await t.sleep(400);
  });

  await step("再生中の画面：一時停止と次の曲、閉じるとアルバム", async () => {
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await t.waitFor(`!!document.querySelector(".stg")`, 5000);
    await t.sleep(600);
    const before = await title();
    await t.evaluate(`(() => { const b = [...document.querySelectorAll(".stg button")].find((x) => x.getAttribute("aria-label") === "次の曲"); b.click(); return true; })()`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.title !== ${JSON.stringify(before)})`, 5000);
    // 画面の曲名は再生の状態を少し遅れて映すので、追いつくまで待つ。
    await t.waitFor(`mto.invoke("player_state").then((p) => document.querySelector(".stg .song")?.innerText === p?.title)`, 3000).catch(() => {});
    const shown = await t.evaluate(`document.querySelector(".stg .song")?.innerText`);
    check(shown === (await title()), "画面の曲名も変わる", { shown, now: await title() });
    await hold();
    await t.press("Escape");
    await t.waitFor(`!document.querySelector(".stg") && document.querySelector(".pg.alp h1")?.innerText === "夜明けの手前"`, 5000);
    await t.sleep(400);
  });

  await step("ホームのジャケットを右クリック →「再生」で流れ、ホームのまま", async () => {
    await t.evaluate(`mto.click("戻る")`);
    await t.waitFor(`mto.has("おすすめ")`, 5000);
    await t.sleep(500);
    await t.rightClick('[data-album="Mio/Hi-Res Sketches"]');
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    await t.evaluate(`(() => { const m = [...document.querySelectorAll("[role=menuitem]")].find((x) => x.innerText.trim().startsWith("再生")); m.click(); return true; })()`);
    await t.waitFor(`mto.invoke("player_state").then((p) => p?.album_key === "Mio/Hi-Res Sketches" && p.playing)`, 5000);
    await hold();
    check(await t.evaluate(`mto.has("おすすめ")`), "ホームのまま");
  });
}
