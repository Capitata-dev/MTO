// 見た目の決まりが、画面によってばらつかないか。
// 1 スクロールする欄：どの画面でもスクロールバーを出さず、続きがある側の端だけフェードする（動きの方針の板の 7）。
// 2 動きの順番：ジャケットが動いている間は、名前や操作を出さない。着いてから出す（板の 2・3）。
import { check, freshApp, step } from "./lib.mjs";

// 今の画面のスクロールする欄を全部調べる。ダイアログの箱そのものは除く（中の欄は調べる）。
const SCAN = `(() => {
  const out = [];
  for (const el of document.querySelectorAll("body *")) {
    const cs = getComputedStyle(el);
    if (!/auto|scroll/.test(cs.overflowY) || el.matches(".c-dialog") || !el.getClientRects().length) continue;
    const name = el.tagName.toLowerCase() + "." + [...el.classList].filter((c) => !["edge", "ft", "fb"].includes(c)).join(".");
    out.push({
      name,
      edge: el.classList.contains("edge"),
      bar: el.offsetWidth - el.clientWidth - parseFloat(cs.borderLeftWidth) - parseFloat(cs.borderRightWidth),
      over: el.scrollHeight > el.clientHeight + 1,
      ft: el.classList.contains("ft"),
      fb: el.classList.contains("fb"),
      top: el.scrollTop,
      mask: cs.maskImage || cs.webkitMaskImage,
    });
  }
  return out;
})()`;

export default async function (t) {
  const problems = [];
  const seen = new Set();
  const look = async (screen) => {
    await t.sleep(700);
    const list = await t.evaluate(SCAN);
    for (const s of list) {
      seen.add(`${screen}: ${s.name}${s.over ? "（続きあり）" : ""}`);
      if (!s.edge) problems.push(`${screen}: ${s.name} に端のフェードが付いていない`);
      if (s.bar > 0) problems.push(`${screen}: ${s.name} にスクロールバー（${s.bar}px）`);
      if (s.over && s.top < 1 && !s.fb) problems.push(`${screen}: ${s.name} は下に続きがあるのに下の端がフェードしていない`);
      if (!s.over && (s.ft || s.fb)) problems.push(`${screen}: ${s.name} は続きがないのにフェードしている`);
      if (!s.mask || s.mask === "none") problems.push(`${screen}: ${s.name} に mask が効いていない`);
    }
    // 続きがある欄は、いちばん下まで送ると下の端のフェードが外れ、上の端に付く。
    const flips = await t.evaluate(`(async () => {
      const r = [];
      for (const el of document.querySelectorAll(".edge")) {
        if (el.scrollHeight <= el.clientHeight + 1 || !el.getClientRects().length) continue;
        const keep = el.scrollTop;
        el.scrollTop = el.scrollHeight;
        await new Promise((ok) => setTimeout(ok, 80));
        r.push({ name: el.className, ft: el.classList.contains("ft"), fb: el.classList.contains("fb") });
        el.scrollTop = keep;
        await new Promise((ok) => setTimeout(ok, 80));
      }
      return r;
    })()`);
    for (const f of flips) if (!f.ft || f.fb) problems.push(`${screen}: ${f.name} をいちばん下まで送っても端が切り替わらない（上 ${f.ft}・下 ${f.fb}）`);
  };
  const home = async () => {
    for (let i = 0; i < 5 && !(await t.evaluate(`mto.has("おすすめ")`)); i++) {
      await t.press("Escape");
      await t.sleep(400);
    }
  };

  await step("起動", () => freshApp(t));

  await step("どの画面でも、スクロールバーを出さず端だけフェードする", async () => {
    await look("ホーム");
    await t.evaluate(`mto.click("すべて見る")`);
    await look("すべて見る");
    await home();
    await t.evaluate(`mto.click('[data-album="Hikari/夜明けの手前"] .a1')`);
    await look("アルバム");
    await t.evaluate(`mto.click(".pg.alp .art .lnk")`);
    await look("アーティスト");
    await home();
    await t.evaluate(`mto.click("最近追加した曲")`);
    await look("まとめ");
    await t.evaluate(`mto.click(".pg.alp .row2 .c-btn.primary")`);
    await t.sleep(300);
    await t.evaluate(`mto.invoke("player_toggle")`);
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await look("再生中");
    await t.press("Escape");
    await home();
    await t.evaluate(`mto.click("設定")`);
    await look("設定");
    await home();
    await t.evaluate(`mto.click("新しいプレイリスト")`);
    await t.sleep(500);
    await t.press("Escape");
    await look("プレイリスト");
    await t.evaluate(`mto.click("曲を編集…")`);
    await look("曲を編集");
    await t.press("Escape");
    await home();
    await t.rightClick('[data-album="Mio/Hi-Res Sketches"]');
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    await t.evaluate(`mto.click("アルバムの情報…")`);
    await look("アルバムの情報");
    await t.press("Escape");
    await t.evaluate(`mto.type("ライブラリを検索", "a")`);
    await look("検索の候補");
    await t.evaluate(`mto.type("ライブラリを検索", "")`);
    console.log("\n    調べた欄：\n    " + [...seen].join("\n    "));
    check(problems.length === 0, "ばらつき", problems);
  });

  // 要素の不透明度を、動きの途中（ms）で測る。
  const opacityAt = async (sel) => t.evaluate(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); return el ? +getComputedStyle(el).opacity : null; })()`);

  await step("アルバムを開くとき：ジャケットが着くまで、名前と曲の一覧は出ない", async () => {
    await home();
    await t.sleep(500);
    await t.evaluate(`document.querySelector('.body [data-album="Mio/Hi-Res Sketches"]').click(), true`);
    await t.sleep(250);
    const mid = { meta: await opacityAt(".pg.alp .hero .meta"), list: await opacityAt(".pg.alp .tc") };
    await t.sleep(600);
    const end = { meta: await opacityAt(".pg.alp .hero .meta"), list: await opacityAt(".pg.alp .tc") };
    check(mid.meta < 0.05 && mid.list < 0.05, "動いている間（250 ms）は出ていない", mid);
    check(end.meta > 0.95 && end.list > 0.95, "着いたあと（850 ms）は出ている", end);
  });

  await step("戻るとき：ジャケットが着くまで、名前とほかのカードは出ない", async () => {
    await t.evaluate(`mto.click("戻る")`);
    await t.sleep(250);
    const name = `.body [data-album="Mio/Hi-Res Sketches"] .a1`;
    const other = `.body [data-album="Hikari/夜明けの手前"]`;
    const mid = { name: await opacityAt(name), other: await opacityAt(other) };
    await t.sleep(600);
    const end = { name: await opacityAt(name), other: await opacityAt(other) };
    check(mid.name < 0.05 && mid.other < 0.05, "動いている間（250 ms）は出ていない", mid);
    check(end.name > 0.95 && end.other > 0.95, "着いたあと（850 ms）は出ている", end);
  });

  await step("再生中の画面を開くとき：曲名は広がり終わってから出る", async () => {
    await t.evaluate(`mto.click("再生中の画面を開く")`);
    await t.sleep(250);
    const mid = await opacityAt(".stg .mt");
    await t.sleep(600);
    const end = await opacityAt(".stg .mt");
    check(mid < 0.05, "広がっている間（250 ms）は出ていない", mid);
    check(end > 0.95, "広がったあと（850 ms）は出ている", end);
    await t.press("Escape");
  });
}
