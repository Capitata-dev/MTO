// アルバムの情報の「MusicBrainz で照合」で候補を選ぶと、タグがファイルに書かれ、
// 標準の並べ方（アルバムアーティスト/アルバム/01 曲名）のフォルダーへファイルが移る。
// MusicBrainz に問い合わせる（ネットにつながっている必要がある）。
// 盤は unknown-cd と同じ「夜明けのうた」。起動したときに自動で調べないよう、設定で止めておく。
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { check, step } from "./lib.mjs";
import { js } from "../jslit.mjs";

const SAMPLES = [9978360, 8748264, 7995624, 8096172, 11110848, 9609096, 9069312, 9467388, 8093820, 9231600, 12286848, 10344096, 8560692];
const ALBUM = "Audio CD EWGlnGzD";
const KEY = `Unknown Artist/${ALBUM}`;

export default async function (t) {
  const FF = path.join(t.ROOT, "..", "..", "ffmpeg", "ffmpeg.exe");
  const oldDir = path.join(t.LIBRARY, "Unknown Artist", ALBUM);

  await step("準備：曲名の分からない盤だけのライブラリ（自動で調べない）", async () => {
    t.reset();
    await t.start({ fresh: true, songs: false });
    fs.mkdirSync(oldDir, { recursive: true });
    SAMPLES.forEach((n, i) => {
      const no = String(i + 1).padStart(2, "0");
      execFileSync(FF, [
        "-hide_banner", "-loglevel", "error", "-y",
        "-f", "lavfi", "-i", "anullsrc=r=44100:cl=stereo", "-af", `atrim=end_sample=${n}`,
        "-c:a", "flac", "-sample_fmt", "s16",
        "-metadata", `title=Track ${no}`, "-metadata", "artist=Unknown Artist", "-metadata", "album_artist=Unknown Artist",
        "-metadata", `album=${ALBUM}`, "-metadata", `track=${i + 1}/${SAMPLES.length}`,
        path.join(oldDir, `${no} Track ${no}.flac`),
      ]);
    });
    fs.writeFileSync(path.join(oldDir, "rip.log"), "log");
    await t.evaluate(`mto.invoke("set_scan", { scan: { on_start: true, lookup_new: false } })`);
    await t.evaluate(`mto.invoke("set_library", { path: ${js(t.LIBRARY)} })`);
    await t.evaluate("location.reload(), true");
    await t.sleep(1000);
    await t.waitFor(`mto.has(${js(`[data-album="${KEY}"]`)})`, 30000);
  });

  await step("アルバムの画面の情報から照合の画面を開くと、候補と移動先が出る", async () => {
    await t.evaluate(`mto.click(${js(`[data-album="${KEY}"]`)})`);
    await t.waitFor(`mto.has(".hero [role=img]")`, 5000);
    await t.rightClick(".hero [role=img]");
    await t.waitFor(`mto.has("[role=menu]")`, 3000);
    await t.evaluate(`mto.click("アルバムの情報…")`);
    await t.waitFor(`mto.has("MusicBrainz で照合")`, 5000);
    await t.evaluate(`mto.click("MusicBrainz で照合")`);
    await t.waitFor(`mto.has(".cand > button")`, 60000);
    const text = await t.evaluate(`mto.text()`);
    check(text.includes("夜明けのうた"), "候補に盤が出る", text.slice(0, 400));
    check(text.includes("移動先"), "移動先が出る", text.slice(0, 400));
  });

  await step("適用すると、タグを書いてフォルダーを移す", async () => {
    await t.evaluate(`mto.click("適用")`);
    await t.waitFor(`mto.has(".hero") && mto.text(".hero").includes("夜明けのうた")`, 60000);
    const albums = await t.evaluate(`mto.invoke("load_library", { force: false }).then((l) => l.albums.map((a) => a.key))`);
    const key = albums.find((k) => k.endsWith("/夜明けのうた"));
    check(!!key, "アルバムの名前が変わる", albums);
    check(!albums.includes(KEY), "元のアルバムは残らない", albums);
    check(!fs.existsSync(oldDir), "元のフォルダーは残らない", oldDir);
    const newDir = path.join(t.LIBRARY, ...key.split("/"));
    const files = fs.existsSync(newDir) ? fs.readdirSync(newDir) : [];
    check(files.filter((f) => f.endsWith(".flac")).length === SAMPLES.length, "曲がすべて移る", files);
    check(files.some((f) => /^01 .+\.flac$/.test(f) && !f.includes("Track")), "ファイル名が曲名になる", files);
    check(files.includes("rip.log"), "曲のほかのファイルも一緒に移る", files);
    const ov = path.join(t.HOME, "MusicTakeOut", "overrides.json");
    const tracks = fs.existsSync(ov) ? Object.keys(JSON.parse(fs.readFileSync(ov, "utf8")).tracks ?? {}) : [];
    check(tracks.length === 0, "アプリの中だけの情報は残らない", tracks);
  });
}
