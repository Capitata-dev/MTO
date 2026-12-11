// 数・容量・時間・日付の書き方。決まりは ui-text.md の「数と単位」と同じ。
// - 容量は 1024 を単位に数える（Windows のエクスプローラーと同じ数になる）。表記は GB / MB / KB。
// - 有効数字 3 けた。100 以上は整数（2.41 GB、24.6 GB、118 GB）。
// - 曲数などの数は 3 けたごとにカンマ。
// - 日付は 7 日以内なら「今日 14:03」「昨日」「3日前」、それより前は日付。今年なら年を省く。
import { isJa } from "./text";

const KB = 1024;
const MB = KB * 1024;
const GB = MB * 1024;
const TB = GB * 1024;

function sig3(v: number): string {
  if (v >= 100) return Math.round(v).toLocaleString("en-US");
  if (v >= 10) return v.toFixed(1);
  return v.toFixed(2);
}

/** 容量を数と単位に分ける（数は大きく、単位は小さく出すため）。 */
export function bytesParts(b: number): [string, string] {
  const v = Math.max(0, b);
  if (v >= TB) return [sig3(v / TB), "TB"];
  if (v >= GB) return [sig3(v / GB), "GB"];
  if (v >= MB) return [sig3(v / MB), "MB"];
  if (v >= KB) return [sig3(v / KB), "KB"];
  return [v === 0 ? "0" : "1", v === 0 ? "GB" : "KB"];
}

export function bytesText(b: number): string {
  const [n, u] = bytesParts(b);
  return `${n} ${u}`;
}

export function count(n: number): string {
  return n.toLocaleString("en-US");
}

/** 再生時間。1 時間未満は 4:05、以上は 1:04:05。 */
export function duration(secs: number): string {
  const s = Math.max(0, Math.round(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/** プレイリストの長さ。「2時間04分」「35分」「2 hr 4 min」。 */
/** 分の数。1分に満たなくても曲があれば「1分」にする（「0分」と出さない）。 */
export function minutesOf(ms: number): number {
  return ms > 0 ? Math.max(1, Math.round(ms / 60_000)) : 0;
}

export function lengthText(ms: number): string {
  const m = minutesOf(ms);
  const h = Math.floor(m / 60);
  const mm = m % 60;
  if (isJa) return h > 0 ? `${h}時間${String(mm).padStart(2, "0")}分` : `${mm}分`;
  return h > 0 ? `${h} hr ${mm} min` : `${mm} min`;
}

/** 「今日 14:03」「昨日 9:12」「3日前」「12月1日」「2025年12月1日」。 */
export function when(unixSecs: number): string {
  const d = new Date(unixSecs * 1000);
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const day = new Date(d);
  day.setHours(0, 0, 0, 0);
  const days = Math.round((today.getTime() - day.getTime()) / 86_400_000);
  const hm = `${d.getHours()}:${String(d.getMinutes()).padStart(2, "0")}`;
  if (days <= 0) return isJa ? `今日 ${hm}` : `Today ${hm}`;
  if (days === 1) return isJa ? `昨日 ${hm}` : `Yesterday ${hm}`;
  if (days <= 7) return isJa ? `${days}日前` : `${days} days ago`;
  const sameYear = d.getFullYear() === today.getFullYear();
  if (isJa) return sameYear ? `${d.getMonth() + 1}月${d.getDate()}日` : `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日`;
  return d.toLocaleDateString("en-US", sameYear ? { month: "short", day: "numeric" } : { year: "numeric", month: "short", day: "numeric" });
}

/** 日付だけ（「2026年11月24日」「Nov 24, 2026」）。 */
export function dateText(unixSecs: number): string {
  const d = new Date(unixSecs * 1000);
  if (isJa) return `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日`;
  return d.toLocaleDateString("en-US", { year: "numeric", month: "short", day: "numeric" });
}

// アーティスト名の区切り。タグには「A feat. B, C」「A with B」のように何人かまとめて入っていることがあるので、
// 1 人ずつに分ける。区切りの言葉（feat. など）は表示のために残す。
// 「／」は前後に空白がなくても区切る。半角の「/」は、前後に空白があるか、両側が 3 文字以上のとき
// （「作曲者/歌手」は分け、「AC/DC」のような短い名前は分けない）。アルバムアーティストとして登録された名前は下の known で分けない。
const ARTIST_SEP = /(\s+(?:feat\.?|ft\.?|featuring|with|vs\.?|×)\s+|\s*[,、;／]\s*|\s+[/&]\s+|(?<=\S{3})\/(?=\S{3}))/i;

// アルバムアーティストとして登録されている名前（「Simon & Garfunkel」など）は、区切りの言葉を含んでいても分けない。
let known = new Set<string>();
/** ライブラリを読んだら呼ぶ。 */
export function setKnownArtists(names: Iterable<string>) {
  known = new Set([...names].map((n) => n.trim().toLowerCase()).filter(Boolean));
}

/** 名前と区切りを交互に並べた列。偶数番目が名前、奇数番目が区切り。 */
export function artistParts(s: string): string[] {
  const name = s.trim();
  if (!name) return [];
  if (known.has(name.toLowerCase())) return [name];
  const out = name.split(ARTIST_SEP);
  // 区切りでは分けたが、分けた先の名前が空になったもの（「A,」など）は前へ戻す。
  const parts: string[] = [];
  for (let i = 0; i < out.length; i += 2) {
    const n = out[i].trim();
    if (!n) continue;
    if (parts.length) parts.push(out[i - 1]);
    parts.push(n);
  }
  return parts;
}

/** 1 人ずつの名前。 */
export function splitArtists(s: string | null | undefined): string[] {
  return artistParts(s ?? "").filter((_, i) => i % 2 === 0);
}

/** 比べるための形にそろえる。全角・半角、大文字・小文字、ひらがな・カタカナの違いを無くす。 */
export function norm(s: string | null | undefined): string {
  return (s ?? "")
    .normalize("NFKC")
    .toLowerCase()
    .replace(/[\u3041-\u3096]/g, (c) => String.fromCharCode(c.charCodeAt(0) + 0x60));
}

/** 同じ人の名前か（そろえた形で比べる）。 */
export const sameName = (a: string, b: string) => norm(a).trim() === norm(b).trim();

/**
 * 検索の言葉が合うか。言葉は空白で区切って、どれも texts のどこかに含まれていれば合う（「Hikari 夜明け」のような組み合わせ）。
 * 空白の有無の違いも無視する。
 */
export function matches(query: string, texts: (string | null | undefined)[]): boolean {
  const words = norm(query).split(/\s+/).filter(Boolean);
  if (!words.length) return false;
  const hay = norm(texts.filter(Boolean).join("\n"));
  const flat = hay.replace(/\s+/g, "");
  return words.every((w) => hay.includes(w) || flat.includes(w));
}

/** その曲に関わる人（アーティストと作曲者を 1 人ずつ）。 */
export function peopleOf(s: { artist: string | null; composer?: string | null }): string[] {
  return [...splitArtists(s.artist), ...splitArtists(s.composer ?? null)];
}
