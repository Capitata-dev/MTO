// 貼り付けた曲名の一覧から、曲名だけを取り出す。Web のページや表からまとめてコピーしたものを想定する。
// 先頭の曲番号（「01.」「1)」「1-01」「Track 1:」など）は、多くの行が番号で始まっているときだけ取る
// （「99 Luftballons」のような曲名を削らないため）。末尾の長さ（「3:45」「(3:45)」）、まわりの引用符、
// 「Disc 1」のような見出しの行、空の行も取る。表（タブ区切り）は、番号でも長さでもない最初の欄を使う。

const DURATION = /^[([]?\d{1,2}:\d{2}(?::\d{2})?[)\]]?$/;
const NUMBER = /^#?\d{1,3}\.?$/;
const LEAD = /^(?:track\s*|tr\.?\s*|#|m-?)?(?:\d{1,2}[-.](?=\d))?(\d{1,3})(?:\s*[.)\]:：．、]\s*|\s+[-–—]\s+|\s+|\s*-(?=\S))(.+)$/i;
const HEADER = /^(?:disc|disk|cd|side|ディスク)\s*[0-9a-z]{1,2}\s*[:：]?$/i;

function cell(line: string): string | null {
  if (!line.includes("\t")) return line;
  const cells = line.split("\t").map((c) => c.trim()).filter(Boolean);
  return cells.find((c) => !NUMBER.test(c) && !DURATION.test(c)) ?? null;
}

function tidy(s: string): string {
  let x = s.trim();
  // 末尾の長さ。「– 3:45」「(3:45)」「[03:45]」
  x = x.replace(/\s*[-–—]?\s*[([]?\d{1,2}:\d{2}(?::\d{2})?[)\]]?\s*$/, "").trim();
  // まわりの引用符
  const q = x.match(/^["“”「『](.*)["“”」』]$/);
  if (q) x = q[1].trim();
  return x;
}

export function parseTitles(text: string): string[] {
  const lines = text
    .split(/\r?\n/)
    .map((l) => l.replace(/ /g, " ").trim())
    .filter((l) => l && !HEADER.test(l))
    .map(cell)
    .filter((l): l is string => !!l && !DURATION.test(l) && !NUMBER.test(l));
  if (lines.length === 0) return [];
  const lead = lines.map((l) => l.match(LEAD));
  const numbered = lead.filter(Boolean).length;
  const strip = numbered >= Math.max(2, Math.ceil(lines.length * 0.8));
  return lines.map((l, i) => tidy(strip && lead[i] ? lead[i]![2] : l)).filter(Boolean);
}
