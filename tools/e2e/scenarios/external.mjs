// アプリの外（エクスプローラーやほかのタグ編集ソフト）でファイルを変えても、記録を引き継ぐ（docs/identity.md）。
// 1 フォルダーの名前を変えても、プレイリストの曲、手で選んだジャケット、機器の曲はそのまま。「増えた曲」にも出ない。
// 2 アルバム名のタグを書き換えても、機器の「同期するアルバム」から外れず、機器の曲も消えない。
// 3 曲を別のフォルダーへ移しても、「増えた曲」に出ない。
// 4 新しい曲を置けば、「増えた曲」に出る。
// 5 アプリを起動し直しても、プレイリストと「同期するアルバム」は今の場所と名前で読める（ファイルには MTO ID で書く）。
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { check, freshApp, registerDevice, step } from "./lib.mjs";
import { js } from "../jslit.mjs";

const songs = (t, dev) => t.deviceFiles(dev).filter((f) => /\.(flac|mp3)$/.test(f));

export default async function (t) {
  const DEV = "ExtDAP";
  const L = t.LIBRARY;
  const FF = path.join(t.ROOT, "..", "..", "ffmpeg", "ffmpeg.exe");
  const ff = (...args) => execFileSync(FF, ["-hide_banner", "-loglevel", "error", "-y", ...args]);
  const scope = () => t.evaluate(`Object.values((await mto.invoke("get_settings")).devices)[0].scope`);
  const playlist = async () => {
    const pl = (await t.evaluate(`mto.invoke("playlists_list")`)).find((p) => p.name === "外のテスト");
    return (await t.evaluate(`mto.invoke("playlist_tracks", { id: ${js(pl.id)} })`)).map((s) => s.id);
  };
  const reload = async () => {
    await t.evaluate(`mto.invoke("load_library", { force: true }).then(() => true)`);
    return (await t.evaluate(`mto.invoke("new_songs")`)).albums.map((a) => a.folder);
  };
  let red = null;

  await step("準備：5 枚を機器に入れ、アルバムを選ぶ設定にし、プレイリストと手で選んだジャケットを作る", async () => {
    await freshApp(t);
    await registerDevice(t, DEV);
    for (const label of ["すべてのアルバム", null, "ドラッグして追加したアルバム"]) {
      if (label === null) {
        await t.waitFor(`mto.has("同期") && !mto.find("同期").disabled`, 10000);
        await t.evaluate(`mto.click("同期")`);
        await t.waitFor(`mto.has("同期完了")`, 120000);
        continue;
      }
      await t.evaluate(`mto.click("機器の設定")`);
      await t.waitFor(`mto.has("同期するアルバム")`);
      await t.evaluate(`mto.choose("同期するアルバム", ${js(label)})`);
      await t.evaluate(`mto.click("保存")`);
      await t.waitFor(`!mto.has("同期するアルバム")`);
    }
    check(songs(t, DEV).length === 17, "機器に 17 曲");
    await t.evaluate(`mto.invoke("playlist_create", { name: "外のテスト", ids: ["Hikari/夜明けの手前/01 はじまりの音.flac", "Old Tapes/Cassette Days/01 Side A.mp3"] })`);
    const png = path.join(t.ROOT, "tmp", "red.png");
    ff("-f", "lavfi", "-i", "color=c=red:s=300x300", "-frames:v", "1", png);
    await t.evaluate(`mto.invoke("set_album_image", { key: "Hikari/夜明けの手前", path: ${js(png)} })`);
    red = await t.evaluate(`mto.invoke("album_cover", { key: "Hikari/夜明けの手前" })`);
  });

  await step("フォルダーの名前を変えても、プレイリストとジャケットはそのまま。増えた曲にも出ない", async () => {
    fs.renameSync(path.join(L, "Hikari", "夜明けの手前"), path.join(L, "Hikari", "夜明けの手前 (2021)"));
    const added = await reload();
    check(added.length === 0, "増えた曲はない", added);
    const p = await playlist();
    check(p[0] === "Hikari/夜明けの手前 (2021)/01 はじまりの音.flac", "プレイリストの曲が新しい場所を指す", p);
    const c = await t.evaluate(`mto.invoke("album_cover", { key: "Hikari/夜明けの手前" })`);
    check(c === red, "手で選んだジャケットのまま");
  });

  await step("アルバム名のタグを書き換えても、同期するアルバムから外れず、機器の曲も消えない", async () => {
    const hl = path.join(L, "Northwind", "Harbor Lights");
    for (const f of fs.readdirSync(hl).filter((f) => f.endsWith(".flac"))) {
      const tmp = path.join(t.ROOT, "tmp", "x.flac");
      ff("-i", path.join(hl, f), "-map", "0", "-c", "copy", "-metadata", "album=Harbor Lights (Remaster)", tmp);
      fs.copyFileSync(tmp, path.join(hl, f));
    }
    const added = await reload();
    check(added.length === 0, "増えた曲はない", added);
    const s = await scope();
    check(s.albums.includes("Northwind/Harbor Lights (Remaster)") && !s.albums.includes("Northwind/Harbor Lights"), "選んだアルバムが新しい名前になる", s);
  });

  await step("曲を別のフォルダーへ移しても増えた曲に出ず、新しい曲を置けば出る", async () => {
    const ct = path.join(L, "Old Tapes", "Cassette Days");
    fs.mkdirSync(path.join(L, "Moved"), { recursive: true });
    fs.renameSync(path.join(ct, "01 Side A.mp3"), path.join(L, "Moved", "01 Side A.mp3"));
    ff("-f", "lavfi", "-i", "sine=frequency=1000:duration=3", "-metadata", "title=Brand New", "-metadata", "artist=Newcomer", "-metadata", "album=Fresh", path.join(L, "Moved", "02 Brand New.flac"));
    const added = await reload();
    check(added.length === 1 && added[0] === "Moved", "新しい曲のフォルダーだけが増えた曲に出る", added);
    const p = await playlist();
    check(p[1] === "Moved/01 Side A.mp3", "プレイリストの曲が移った先を指す", p);
  });

  await step("同期しても、機器から消える曲はない", async () => {
    await t.evaluate(`location.reload(), true`);
    await t.sleep(1500);
    await t.waitFor(`mto.has(".dvb")`, 15000);
    const text = await t.evaluate(`document.querySelector(".dvb")?.innerText ?? ""`);
    check(!text.includes("削除"), "消す予定の曲がない", text);
    const before = songs(t, DEV).length;
    if (await t.evaluate(`mto.has("同期") && !mto.find("同期").disabled`)) {
      await t.evaluate(`mto.click("同期")`);
      await t.waitFor(`mto.has("同期完了")`, 120000);
    }
    check(songs(t, DEV).length >= before, "機器の曲が減らない", songs(t, DEV));
  });

  await step("起動し直しても、プレイリストと同期するアルバムを今の場所と名前で読める。ファイルには MTO ID で書く", async () => {
    const disk = JSON.parse(fs.readFileSync(path.join(t.HOME, "MusicTakeOut", "playlists.json"), "utf8"));
    const list = disk.lists.find((l) => l.name === "外のテスト");
    check(list.tracks.every((x) => /^[0-9a-f-]{36}$/.test(x)), "playlists.json の曲は MTO ID", list.tracks);
    t.stop();
    await t.start();
    await t.waitFor(`mto.has("夜明けの手前")`, 30000);
    const p = await playlist();
    check(p[0] === "Hikari/夜明けの手前 (2021)/01 はじまりの音.flac" && p[1] === "Moved/01 Side A.mp3", "プレイリストの曲", p);
    const s = await scope();
    check(s.albums.includes("Northwind/Harbor Lights (Remaster)"), "同期するアルバム", s);
  });
}
