// 表記の点検。design/ui-text.md の「書き方」と、言葉の決まり（text.ts の先頭）に合っているかを機械で見る。
//   node tools/e2e/wording.mjs            text.ts の日本語の文言を見る
//   （audit-all.mjs を流したあとなら、画面に出ていた文字 target/e2e/audit/*-text.json も見る）
// 結果は target/e2e/audit/wording.md。
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(here, "..", "..");
const TEXT_TS = path.join(ROOT, "apps", "mto-app", "ui", "src", "text.ts");
const UI_TEXT = path.resolve(ROOT, "..", "design", "ui-text.md");
const OUT = path.join(ROOT, "target", "e2e", "audit");

/** Markdown の表のセルに入れる文字。\ を先に、次に | をエスケープする。 */
const mdCell = (s) => s.replace(/\\/g, "\\\\").replace(/\|/g, "\\|");

/** 決まり。re に当たったら msg を出す。 */
export const RULES = [
  { re: /してください|して下さい/, msg: "「〜してください」は使わない" },
  { re: /できます|しています|しました。|されます。/, msg: "「〜できます／〜しています」の文は使わない（結果だけを短く）" },
  { re: /[!！]/, msg: "感嘆符は使わない" },
  { re: /ようこそ|さあ/, msg: "呼びかけは使わない" },
  { re: /\.\.\./, msg: "「...」ではなく「…」" },
  { re: /\d\s+(曲|枚|つ|分|件|台|秒|時間|日)(?![a-zA-Z名目])/, msg: "曲・枚・つ・分などは数字に詰める（「12曲」）" },
  { re: /\d(GB|MB|KB|TB|kHz|kbps|bit|%)/, msg: "GB・MB・kHz・bit・% の前は半角スペース" },
  { re: /\S·|·\S/, msg: "区切りの「·」の前後は半角スペース" },
  { re: /送る|送信します|送ります/, msg: "機器へは「転送」、アプリと機器の間は「同期」。「送る」は使わない" },
  { re: /デバイス/, msg: "「デバイス」ではなく「機器」" },
  { re: /キュー(?!ブ)/, msg: "「キュー」ではなく「再生待ち」" },
  { re: /プレイヤー/, msg: "「プレイヤー」ではなく「プレーヤー」" },
  { re: /フォルダ(?!ー)/, msg: "「フォルダ」ではなく「フォルダー」" },
  { re: /ユーザ(?!ー)|サーバ(?!ー)|コンピュータ(?!ー)|メモリ(?!ー)|ドライバ(?!ー)/, msg: "長音を付ける（ユーザー・サーバー・コンピューター・ドライバー）" },
  { re: /～/, msg: "範囲は「〜」ではなく「–」か「から」。波ダッシュの全角チルダは使わない" },
  { re: /[０-９Ａ-Ｚａ-ｚ]/, msg: "全角の英数字は使わない" },
  { re: /\([^)]*[ぁ-んァ-ン一-龠][^)]*\)/, msg: "日本語を囲むかっこは全角「（）」" },
  { re: /　/, msg: "全角スペースは使わない" },
  { re: /[ぁ-んァ-ン一-龠] (?!から|と同期)[ぁ-んァ-ン一-龠]/, msg: "日本語どうしの間に半角スペース（名前のあとの「 から」「 と同期中」は名前が英字のこともあるのでよい）" },
  { re: /^\s|\s$/, msg: "前後に空白がある" },
];

/** 言い方の揺れ。同じ意味の言葉が両方出ていたら知らせる。 */
export const PAIRS = [
  ["削除", "消去"],
  ["取り込み", "インポート"],
  ["設定を開く", "設定…"],
  ["アートワーク", "ジャケット"],
  ["トラック", "曲"],
  ["楽曲", "曲"],
  ["アルバムアート", "ジャケット"],
  ["接続中", "つないでいる"],
  ["外す", "取り外す"],
  ["すべて", "全部"],
];

/** text.ts の ja の中の文字（キーごと）。テンプレートの ${…} は「#」に置き換える。 */
export function jaStrings() {
  const src = fs.readFileSync(TEXT_TS, "utf8");
  const a = src.indexOf("const ja = {"), b = src.indexOf("\nconst en");
  const body = src.slice(a, b);
  const out = [];
  // ${…} の中の入れ子の文字（`…` や "…"）は、外側の文字の一部ではないので先に # に置き換える。
  let flat = "";
  for (let i = 0; i < body.length; i++) {
    if (body[i] === "$" && body[i + 1] === "{") {
      let depth = 0, j = i + 1;
      for (; j < body.length; j++) {
        if (body[j] === "{") depth++;
        else if (body[j] === "}" && --depth === 0) break;
      }
      flat += "#" + "\n".repeat((body.slice(i, j + 1).match(/\n/g) ?? []).length);
      i = j;
    } else flat += body[i];
  }
  const lines = flat.split("\n");
  let key = "";
  lines.forEach((line, i) => {
    const k = /^\s{2}([A-Za-z0-9_]+)\s*:/.exec(line);
    if (k) key = k[1];
    if (/^\s*\/\//.test(line)) return;
    for (const m of line.matchAll(/"((?:[^"\\]|\\.)*)"|`((?:[^`\\]|\\.)*)`/g)) {
      const s = (m[1] ?? m[2]).replace(/\$\{[^}]*\}/g, "#");
      if (!/[ぁ-んァ-ン一-龠]/.test(s)) continue;
      out.push({ key, line: i + src.slice(0, a).split("\n").length, s, template: m[2] !== undefined });
    }
  });
  return out;
}

export function check(texts) {
  const hits = [];
  for (const x of texts) for (const r of RULES) if (r.re.test(x.s)) hits.push({ ...x, msg: r.msg });
  const all = texts.map((x) => x.s).join("\n");
  const pairs = PAIRS.filter(([a, b]) => all.includes(a) && all.includes(b)).map(([a, b]) => ({
    a, b,
    where: [...texts.filter((x) => x.s.includes(a)).slice(0, 4), ...texts.filter((x) => x.s.includes(b) && !x.s.includes(a)).slice(0, 4)].map((x) => `${x.where ?? x.key}: ${x.s}`),
  }));
  return { hits, pairs };
}

/** ボタンの「…」の揺れ：同じ言葉が「…」ありとなしの両方で出ているもの。 */
export function ellipsis(texts) {
  // ダイアログの見出し（キーが Title・Head で終わる）や読み上げは「…」なしでよい。ボタンどうしの揺れだけを見る。
  const plain = new Set(texts.filter((x) => !/(Title|Head|Label|Card)$/.test(x.key ?? "")).map((x) => x.s.trim()));
  const dots = new Set(texts.map((x) => x.s.trim()).filter((s) => s.endsWith("…")));
  return [...dots].filter((s) => plain.has(s.slice(0, -1)));
}

/** text.ts のキーのうち、画面のどこからも使われていないもの。 */
export function unusedKeys() {
  const src = fs.readFileSync(TEXT_TS, "utf8");
  const a = src.indexOf("const ja = {"), b = src.indexOf("\nconst en");
  const keys = [...src.slice(a, b).matchAll(/^\s{2}([A-Za-z0-9_]+)\s*:/gm)].map((m) => m[1]);
  const dir = path.dirname(TEXT_TS);
  const code = fs.readdirSync(dir).filter((f) => /\.(tsx?|mts)$/.test(f) && f !== "text.ts").map((f) => fs.readFileSync(path.join(dir, f), "utf8")).join("\n");
  const rest = src.slice(b);
  return keys.filter((k) => !new RegExp(`\\.${k}\\b|\\["${k}"\\]`).test(code) && !new RegExp(`\\b(t|ja|en)\\.${k}\\b`).test(rest));
}

/** text.ts にあって ui-text.md にない文言（デザインの一覧と食い違っているもの）。 */
export function missingFromList(texts) {
  if (!fs.existsSync(UI_TEXT)) return [];
  const md = fs.readFileSync(UI_TEXT, "utf8");
  const v4 = fs.existsSync(UI_TEXT.replace(".md", "-v4.md")) ? fs.readFileSync(UI_TEXT.replace(".md", "-v4.md"), "utf8") : "";
  return texts.filter((x) => !x.template && x.s.length >= 2 && !md.includes(x.s)).map((x) => ({ ...x, v4: v4.includes(x.s) }));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const unused = unusedKeys();
  const ts = jaStrings().filter((x) => !unused.includes(x.key));
  const r = check(ts);
  const el = ellipsis(ts);
  const miss = missingFromList(ts);
  // 画面に出ていた文字（audit-all.mjs が書いたもの）。
  const screens = fs.existsSync(OUT) ? fs.readdirSync(OUT).filter((f) => f.endsWith("-text.json")) : [];
  const live = screens.flatMap((f) => JSON.parse(fs.readFileSync(path.join(OUT, f), "utf8")).map((s) => ({ where: f.replace("-text.json", ""), s })));
  const rl = check(live);
  let md = "# 表記の点検\n\n";
  md += `## text.ts の決まり違い（${r.hits.length}）\n\n| キー | 行 | 文言 | 決まり |\n|---|---|---|---|\n`;
  for (const h of r.hits) md += `| ${h.key} | ${h.line} | ${mdCell(h.s)} | ${h.msg} |\n`;
  md += `\n## 画面に出ていた文字の決まり違い（${rl.hits.length}）\n\n| 画面 | 文字 | 決まり |\n|---|---|---|\n`;
  for (const h of rl.hits) md += `| ${h.where} | ${mdCell(h.s).slice(0, 80)} | ${h.msg} |\n`;
  md += `\n## 言い方の揺れ（${r.pairs.length + rl.pairs.length}）\n\n`;
  for (const p of [...r.pairs, ...rl.pairs]) md += `- 「${p.a}」と「${p.b}」\n${p.where.map((w) => `  - ${w}`).join("\n")}\n`;
  md += `\n## 「…」の揺れ（${el.length}）\n\n${el.map((s) => `- ${s}`).join("\n")}\n`;
  md += `\n## 使われていないキー（${unused.length}）\n\n${unused.join("、")}\n`;
  md += `\n## ui-text.md にない文言（${miss.length}。うち v4 の一覧にはある ${miss.filter((m) => m.v4).length}）\n\n| キー | 行 | 文言 | v4 |\n|---|---|---|---|\n`;
  for (const m of miss) md += `| ${m.key} | ${m.line} | ${m.s} | ${m.v4 ? "あり" : ""} |\n`;
  fs.mkdirSync(OUT, { recursive: true });
  fs.writeFileSync(path.join(OUT, "wording.md"), md);
  console.log(`使われていない ${unused.length}、決まり違い ${r.hits.length}（画面 ${rl.hits.length}）、揺れ ${r.pairs.length + rl.pairs.length}、「…」の揺れ ${el.length}、一覧にない ${miss.length} → ${path.join(OUT, "wording.md")}`);
}
