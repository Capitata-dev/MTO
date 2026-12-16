// 機器にあって PC にないアルバムを取り込む。
// MTO が入れたアルバムを PC から消すと「PC にないアルバム」に出る。手で入れた曲は、PC に同じアルバムがなければ出る。
// 取り込むとライブラリに戻り、機器の曲はそのまま MTO の管理に戻る（送り直さない・削除しない）。
import fs from "node:fs";
import path from "node:path";
import { check, freshApp, registerDevice, step } from "./lib.mjs";

const songs = (t, dev) => t.deviceFiles(dev).filter((f) => /\.(flac|mp3|m4a|opus|wav)$/.test(f));

export default async function (t) {
  const DEV = "ImportDAP";
  const album = path.join(t.LIBRARY, "Hikari", "夜明けの手前");
  const keep = path.join(t.ROOT, "keep-hikari");
  const tapes = path.join(t.LIBRARY, "Old Tapes", "Cassette Days");
  const keepTapes = path.join(t.ROOT, "keep-tapes");
  let music = "";
  try {
    await step("起動して登録し、1枚を同期", async () => {
      await freshApp(t);
      await registerDevice(t, DEV);
      await t.drag(`[data-album="Hikari/夜明けの手前"]`, ".dvb");
      await t.waitFor(`mto.has("同期") && !mto.find("同期").disabled`, 10000);
      await t.evaluate(`mto.click("同期")`);
      await t.waitFor(`mto.has("同期完了")`, 120000);
      check(songs(t, DEV).length === 4, "4曲", songs(t, DEV));
      music = await t.evaluate(`Object.values((await mto.invoke("get_settings")).devices)[0].music_dir`);
    });

    await step("手で入れた曲は、PC に同じアルバムがあれば出ない", async () => {
      const src = path.join(t.LIBRARY, "Northwind", "Harbor Lights");
      const dst = path.join(t.DEVICES, DEV, music, "Hand", "Harbor Lights");
      fs.mkdirSync(dst, { recursive: true });
      for (const f of fs.readdirSync(src).filter((f) => /\.(flac|mp3)$/.test(f))) fs.copyFileSync(path.join(src, f), path.join(dst, f));
      // PC にないアルバムを手で入れる（ライブラリからは外しておく）。
      const dst2 = path.join(t.DEVICES, DEV, music, "Hand", "Tapes");
      fs.mkdirSync(dst2, { recursive: true });
      for (const f of fs.readdirSync(tapes).filter((f) => /\.(flac|mp3)$/.test(f))) fs.copyFileSync(path.join(tapes, f), path.join(dst2, f));
      fs.rmSync(keepTapes, { recursive: true, force: true });
      fs.cpSync(tapes, keepTapes, { recursive: true });
      fs.rmSync(tapes, { recursive: true, force: true });
    });

    await step("PC から消したアルバムと、手で入れた PC にないアルバムが出る", async () => {
      fs.rmSync(keep, { recursive: true, force: true });
      fs.cpSync(album, keep, { recursive: true });
      fs.rmSync(album, { recursive: true, force: true });
      await t.evaluate(`mto.invoke("load_library", { force: true }).then(() => true)`);
      t.unplug(DEV);
      await t.sleep(3000);
      t.plug(DEV);
      await t.waitFor(`[...document.querySelectorAll("h3")].some((h) => h.textContent === "PC にないアルバム") && !mto.has("検索しています…")`, 20000);
      const titles = await t.evaluate(`[...document.querySelectorAll(".alb.only .a1")].map((e) => e.textContent)`);
      check(titles.length === 2 && titles.includes("夜明けの手前") && titles.includes("Cassette Days"), "PC にない2枚だけが出る", titles);
    });

    await step("取り込むとライブラリに戻り、機器はそのまま", async () => {
      await t.evaluate(`mto.click("取り込む…")`);
      await t.waitFor(`mto.has("PC に取り込む")`);
      const text = await t.evaluate(`document.querySelector(".c-dialog").innerText`);
      check(text.includes("2枚") && text.includes("4曲") && text.includes("2曲"), "2枚・4曲と2曲", text);
      await t.evaluate(`[...document.querySelectorAll(".c-dialog button")].find((b) => b.textContent === "取り込む").click(), true`);
      await t.waitFor(`!document.querySelector(".c-dialog")`, 30000);
      const back = fs.existsSync(album) ? fs.readdirSync(album).filter((f) => /\.(flac|mp3)$/.test(f)) : [];
      check(back.length === 4, "ライブラリに4曲が戻る", back);
      const hand = path.join(t.LIBRARY, "Hand", "Tapes");
      const handBack = fs.existsSync(hand) ? fs.readdirSync(hand).filter((f) => /\.(flac|mp3)$/.test(f)) : [];
      check(handBack.length === 2, "手で入れた2曲は、機器と同じ並びでライブラリに入る", handBack);
      const dev = await t.evaluate(`Object.values((await mto.invoke("get_settings")).devices)[0]`);
      check(dev.scope.albums.length === 2, "2枚とも同期の対象に入っている", dev.scope);
      await t.sleep(2000);
      const disabled = await t.evaluate(`mto.has("同期") ? mto.find("同期").disabled : true`);
      check(disabled, "同期するものがない（送り直しも削除もしない）", disabled);
      check(songs(t, DEV).length === 4 + 3 + 2, "機器の曲はそのまま（4曲＋手で入れた3曲と2曲）", songs(t, DEV));
      const gone = await t.evaluate(`![...document.querySelectorAll("h3")].some((h) => h.textContent === "PC にないアルバム")`);
      check(gone, "段が消える", gone);
    });
  } finally {
    // 次のシナリオのために、ライブラリを元に戻す。
    fs.rmSync(path.join(t.LIBRARY, "Hand"), { recursive: true, force: true });
    if (fs.existsSync(keepTapes)) {
      fs.rmSync(tapes, { recursive: true, force: true });
      fs.cpSync(keepTapes, tapes, { recursive: true });
      fs.rmSync(keepTapes, { recursive: true, force: true });
    }
    if (fs.existsSync(keep)) {
      fs.rmSync(album, { recursive: true, force: true });
      fs.cpSync(keep, album, { recursive: true });
      fs.rmSync(keep, { recursive: true, force: true });
    }
  }
}
