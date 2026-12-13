// 曲名の分からないまま取り込んだ CD（「Audio CD xxxxxxxx」）が、増えた曲でなくても、起動したときに
// Disc ID で調べ直されて曲名が付く。MusicBrainz に問い合わせる（ネットにつながっている必要がある）。
// 盤は MusicBrainz に Disc ID が登録されている「夜明けのうた」（13 曲）。曲の長さだけを合わせた無音の FLAC で作る。
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { check, step } from "./lib.mjs";
import { js } from "../jslit.mjs";

// 各曲のサンプル数（44.1 kHz）。足していくと目次になり、Disc ID が EWGlnGzD… になる。
const SAMPLES = [9978360, 8748264, 7995624, 8096172, 11110848, 9609096, 9069312, 9467388, 8093820, 9231600, 12286848, 10344096, 8560692];
const ALBUM = "Audio CD EWGlnGzD";

export default async function (t) {
  const FF = path.join(t.ROOT, "..", "..", "ffmpeg", "ffmpeg.exe");
  const albums = () => t.evaluate(`mto.invoke("load_library", { force: false }).then((l) => l.albums.map((a) => a.title))`);

  await step("準備：曲名の分からない盤を、最初からライブラリにあるものとして置く", async () => {
    t.reset();
    await t.start({ fresh: true });
    const dir = path.join(t.LIBRARY, "Unknown Artist", ALBUM);
    fs.mkdirSync(dir, { recursive: true });
    SAMPLES.forEach((n, i) => {
      const no = String(i + 1).padStart(2, "0");
      execFileSync(FF, [
        "-hide_banner", "-loglevel", "error", "-y",
        "-f", "lavfi", "-i", "anullsrc=r=44100:cl=stereo", "-af", `atrim=end_sample=${n}`,
        "-c:a", "flac", "-sample_fmt", "s16",
        "-metadata", `title=Track ${no}`, "-metadata", "artist=Unknown Artist", "-metadata", "album_artist=Unknown Artist",
        "-metadata", `album=${ALBUM}`, "-metadata", `track=${i + 1}/${SAMPLES.length}`,
        path.join(dir, `${no} Track ${no}.flac`),
      ]);
    });
    // 最初に読むライブラリなので、どの曲も「増えた曲」にはならない。
    await t.evaluate(`mto.invoke("set_library", { path: ${js(t.LIBRARY)} })`);
    await t.evaluate("location.reload(), true");
    await t.sleep(1000);
    await t.waitFor(`mto.has("夜明けの手前")`, 30000);
  });

  await step("増えた曲がなくても、Disc ID で調べて曲名を付ける", async () => {
    const added = await t.evaluate(`mto.invoke("new_songs").then((v) => v.albums.length)`);
    check(added === 0, "増えた曲はない", added);
    await t.waitFor(`mto.has("夜明けのうた")`, 60000);
    const titles = await albums();
    check(titles.includes("夜明けのうた"), "アルバムの名前が付く", titles);
    check(!titles.includes(ALBUM), "「Audio CD」のアルバムは残らない", titles);
  });
}
