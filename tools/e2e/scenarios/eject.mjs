// 同期のあと安全に取り外す。同期完了のカードの「取り外す」で、機器が取り外され（試験では抜いたのと同じ）、
// 「安全に取り外せます」と出る。機器の右クリックにも「取り外す」がある。
import fs from "node:fs";
import path from "node:path";
import { check, freshApp, registerDevice, step } from "./lib.mjs";

export default async function (t) {
  const DEV = "EjectDAP";
  await step("登録して同期すると、完了のカードに「取り外す」が出る", async () => {
    await freshApp(t);
    await registerDevice(t, DEV);
    await t.drag(`[data-album="Hikari/夜明けの手前"]`, ".dvb");
    await t.waitFor(`mto.has("同期") && !mto.find("同期").disabled`, 10000);
    await t.evaluate(`mto.click("同期")`);
    await t.waitFor(`mto.has("同期完了")`, 120000);
    check(await t.evaluate(`mto.has("取り外す")`), "取り外すボタン");
  });

  await step("右クリックのメニューにもある", async () => {
    await t.rightClick(".dvb");
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    const items = await t.evaluate(`[...document.querySelectorAll("[role=menuitem]")].map((x) => x.innerText.split("\\n")[0].trim())`);
    check(items.includes("取り外す"), "メニューの項目", items);
    await t.evaluate(`mto.key("Escape")`);
    await t.waitFor(`!mto.has("[role=menu]")`, 3000);
  });

  await step("「取り外す」で取り外され、そう出る", async () => {
    await t.evaluate(`mto.click("取り外す")`);
    await t.waitFor(`document.body.innerText.includes("${DEV} を安全に取り外せます")`, 15000);
    check(!fs.existsSync(path.join(t.DEVICES, DEV)) && fs.existsSync(path.join(t.DEVICES, `_${DEV}`)), "抜いたのと同じ");
    // 「閉じる」はウィンドウのボタンにもあるので、知らせの中のボタンを押す。
    await t.evaluate(`document.querySelector(".c-pop .acts button").click(), true`);
    await t.waitFor(`!document.querySelector(".c-pop") && !mto.has(".dvb")`, 15000);
  });
}
