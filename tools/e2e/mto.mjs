#!/usr/bin/env node
// Music Take-Out の動作を、ふだんのアプリや本物の機器に触れずに試す道具。
//
// テスト用のアプリ（target/debug の music-take-out.exe の写し）を、次のように分けて起動する。
// - 設定・ライブラリの控え・キャッシュ：target/e2e/home（LOCALAPPDATA をここに向ける）
// - 機器：target/e2e/devices の中の各フォルダーが、取り外せるドライブに見える（MTO_TEST_DEVICES）。
//   本物の機器は一つも見えない。名前を `_` で始めると「外れている」。
// - 曲：target/e2e/library（`songs` で作る。FFmpeg のサイン波に、タグとジャケットを付ける）
// - 通知：画面に出さず target/e2e/home/MusicTakeOut/test-notifications.log に書く。
// - 画面：WebView2 のリモートデバッグ（CDP）でつなぎ、JavaScript を動かしたり画面を撮ったりする。
//
// 画面は Vite（localhost:5174）から読む。`tauri dev` が動いていなければ、この道具が Vite を起動する。
// 使い方は README.md。
import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { js } from "./jslit.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
export const REPO = path.resolve(here, "..", "..");
export const ROOT = path.join(REPO, "target", "e2e");
export const HOME = path.join(ROOT, "home");
export const DEVICES = path.join(ROOT, "devices");
export const LIBRARY = path.join(ROOT, "library");
const BIN = path.join(ROOT, "bin");
const STATE = path.join(ROOT, "state.json");
const PORT = 9333;
const VITE_PORT = 5174;
const FFMPEG = path.join(REPO, "ffmpeg", "ffmpeg.exe");

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function readState() {
  try {
    return JSON.parse(fs.readFileSync(STATE, "utf8"));
  } catch {
    return {};
  }
}
function writeState(s) {
  fs.mkdirSync(ROOT, { recursive: true });
  fs.writeFileSync(STATE, JSON.stringify(s, null, 2));
}

function portOpen(port) {
  // Vite は ::1 だけで待つことがあるので、両方を見る。
  const one = (host) =>
    new Promise((resolve) => {
      const s = net.connect(port, host);
      s.once("connect", () => (s.destroy(), resolve(true)));
      s.once("error", () => resolve(false));
    });
  return Promise.all([one("127.0.0.1"), one("::1")]).then(([a, b]) => a || b);
}

function alive(pid) {
  if (!pid) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

// ---- 曲 ----

/** テスト用の曲を作る。albums は [{ artist, album, year, tracks: [title...], cover?: "red", discs?: 2 }]。 */
export function makeSongs(albums = DEFAULT_ALBUMS, dir = LIBRARY) {
  fs.mkdirSync(dir, { recursive: true });
  const tmp = path.join(ROOT, "tmp");
  fs.mkdirSync(tmp, { recursive: true });
  for (const a of albums) {
    const folder = path.join(dir, safe(a.albumArtist ?? a.artist), safe(a.album));
    fs.mkdirSync(folder, { recursive: true });
    let cover = null;
    if (a.cover) {
      cover = path.join(tmp, `${a.cover}.png`);
      if (!fs.existsSync(cover)) ff(["-f", "lavfi", "-i", `color=c=${a.cover}:s=300x300`, "-frames:v", "1", cover]);
    }
    const discs = a.discs ?? 1;
    // タグの中身を変えたら、作り直す（同じ名前のファイルはふつう作り直さない）。
    const stamp = path.join(folder, ".tags-v2");
    if (!fs.existsSync(stamp)) {
      for (const f of fs.readdirSync(folder)) if (!f.startsWith(".") && !f.endsWith(".png")) fs.rmSync(path.join(folder, f), { force: true });
      fs.writeFileSync(stamp, "");
    }
    a.tracks.forEach((title, i) => {
      const disc = discs > 1 ? Math.floor((i * discs) / a.tracks.length) + 1 : 1;
      const no = i + 1;
      const ext = a.format ?? "flac";
      const file = path.join(folder, `${discs > 1 ? `${disc}-` : ""}${String(no).padStart(2, "0")} ${safe(title)}.${ext}`);
      if (fs.existsSync(file)) return;
      const secs = a.seconds ?? 6;
      const args = ["-f", "lavfi", "-i", `sine=frequency=${220 + no * 40}:sample_rate=${a.rate ?? 44100}:duration=${secs}`];
      if (cover && ext !== "wav") args.push("-i", cover, "-map", "0:a", "-map", "1:v", "-disposition:v", "attached_pic", "-c:v", "png");
      const meta = { title, artist: a.trackArtists?.[i] ?? a.artist, album: a.album, album_artist: a.albumArtist ?? a.artist, track: `${no}/${a.tracks.length}`, date: String(a.year ?? 2020), genre: a.genre ?? "Test" };
      if (discs > 1) meta.disc = `${disc}/${discs}`;
      if (a.composer) meta.composer = a.composer;
      for (const [k, v] of Object.entries(meta)) args.push("-metadata", `${k}=${v}`);
      if (ext === "flac") args.push("-c:a", "flac", "-sample_fmt", a.bits === 24 ? "s32" : "s16");
      if (ext === "mp3") args.push("-c:a", "libmp3lame", "-b:a", "192k");
      args.push(file);
      ff(args);
    });
  }
  return dir;
}

export const DEFAULT_ALBUMS = [
  { artist: "Hikari", album: "夜明けの手前", year: 2021, cover: "orange", tracks: ["はじまりの音", "白い朝", "遠回り", "灯り"] },
  // 作曲者のタグと、feat. の付いた曲（自分のアルバムを持たない人）を確かめるため。
  { artist: "Northwind", album: "Harbor Lights", year: 2019, cover: "steelblue", composer: "Kenji Aoyama", trackArtists: [null, null, "Northwind feat. Sora"], tracks: ["Paper Planes", "Harbor Lights", "Low Tide"] },
  { artist: "Various Artists", album: "Test Soundtrack", year: 2023, cover: "seagreen", discs: 2, tracks: ["Opening", "Theme A", "Theme B", "Interlude", "Theme C", "Ending"] },
  { artist: "Mio", album: "Hi-Res Sketches", year: 2024, cover: "plum", rate: 96000, bits: 24, tracks: ["Sketch 1", "Sketch 2"] },
  { artist: "Old Tapes", album: "Cassette Days", year: 2001, format: "mp3", tracks: ["Side A", "Side B"] },
];

function safe(s) {
  return s.replace(/[\\/:*?"<>|]/g, "_");
}
function ff(args) {
  execFileSync(FFMPEG, ["-hide_banner", "-loglevel", "error", "-y", ...args], { stdio: ["ignore", "ignore", "inherit"] });
}

// ---- 機器 ----

/** 偽の機器をつなぐ（なければ作る）。capacity はバイト数。 */
export function plug(name, capacity) {
  fs.mkdirSync(DEVICES, { recursive: true });
  const on = path.join(DEVICES, name);
  const off = path.join(DEVICES, `_${name}`);
  if (fs.existsSync(off) && !fs.existsSync(on)) fs.renameSync(off, on);
  fs.mkdirSync(on, { recursive: true });
  if (capacity) fs.writeFileSync(`${on}.capacity`, String(capacity));
  return on;
}
/** 偽の機器を外す（フォルダーの名前を `_` で始める）。 */
export function unplug(name) {
  const on = path.join(DEVICES, name);
  const off = path.join(DEVICES, `_${name}`);
  if (fs.existsSync(on)) {
    fs.rmSync(off, { recursive: true, force: true });
    fs.renameSync(on, off);
  }
}
/** 機器の中のファイル（相対パス、`/` 区切り）。 */
export function deviceFiles(name) {
  const root = path.join(DEVICES, name);
  const out = [];
  const walk = (d) => {
    for (const e of fs.readdirSync(d, { withFileTypes: true })) {
      const p = path.join(d, e.name);
      if (e.isDirectory()) walk(p);
      else out.push(path.relative(root, p).replace(/\\/g, "/"));
    }
  };
  if (fs.existsSync(root)) walk(root);
  return out.sort();
}
export function notifications() {
  const f = path.join(HOME, "MusicTakeOut", "test-notifications.log");
  return fs.existsSync(f) ? fs.readFileSync(f, "utf8").trim().split("\n").filter(Boolean).map((l) => l.split("\t")) : [];
}

// ---- 起動・終了 ----

export async function start({ fresh = false, songs = true } = {}) {
  const st = readState();
  if (alive(st.pid)) return st;
  if (fresh) reset();
  fs.mkdirSync(path.join(HOME, "MusicTakeOut"), { recursive: true });
  fs.mkdirSync(DEVICES, { recursive: true });
  if (songs) makeSongs();
  // 画面（Vite）。tauri dev が動いていればそれを使う。
  let vitePid = st.vitePid;
  if (!(await portOpen(VITE_PORT))) {
    const ui = path.join(REPO, "apps", "mto-app", "ui");
    const v = spawn(process.execPath, [path.join(ui, "node_modules", "vite", "bin", "vite.js"), "--port", String(VITE_PORT), "--strictPort"], { cwd: ui, detached: true, stdio: "ignore", windowsHide: true });
    v.unref();
    vitePid = v.pid;
    for (let i = 0; i < 60 && !(await portOpen(VITE_PORT)); i++) await sleep(500);
  }
  // 動いている exe は書き換えられないので、写しを起動する。
  // MTO_E2E_EXE があれば、その exe（インストーラーで入れたものなど）をその場で起動し、FFmpeg は自分で探させる
  // （同梱の FFmpeg が見つかるかも確かめるため）。
  const installed = process.env.MTO_E2E_EXE;
  let exe = installed;
  if (!installed) {
    const src = path.join(REPO, "target", "debug", "music-take-out.exe");
    if (!fs.existsSync(src)) throw new Error(`${src} がありません。先に cargo build -p mto-app を実行してください`);
    fs.mkdirSync(BIN, { recursive: true });
    exe = path.join(BIN, "music-take-out.exe");
    await copyWhenFree(src, exe);
  }
  const log = fs.openSync(path.join(ROOT, "app.log"), "w");
  const p = spawn(exe, [], { env: appEnv(installed), detached: true, stdio: ["ignore", log, log] });
  p.unref();
  const s = { pid: p.pid, vitePid, startedAt: Date.now(), exe };
  writeState(s);
  await pageReady();
  return s;
}

/** 止めた直後の exe は、Windows がしばらく使用中のまま持っている。空くまで待ってから写す。 */
async function copyWhenFree(src, dest) {
  for (let i = 0; ; i++) {
    try {
      fs.copyFileSync(src, dest);
      return;
    } catch (e) {
      if (!["EBUSY", "EPERM"].includes(e.code) || i >= 40) throw e;
      await sleep(250);
    }
  }
}

function appEnv(installed) {
  return {
    ...process.env,
    LOCALAPPDATA: HOME,
    MTO_TEST_DEVICES: DEVICES,
    ...(installed ? {} : { MTO_FFMPEG: FFMPEG }),
    WEBVIEW2_USER_DATA_FOLDER: path.join(HOME, "webview"),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
  };
}

/** 画面が読み込まれるまで待つ。 */
async function pageReady() {
  for (let i = 0; i < 120; i++) {
    try {
      const r = await evaluate("document.readyState === 'complete' && !!window.__TAURI_INTERNALS__");
      if (r) return;
    } catch {}
    await sleep(500);
  }
}

/** 閉じたウィンドウを開き直す（テストのときは、通知領域のアイコンの代わりに合図のファイルを置く）。 */
export async function reopen() {
  fs.writeFileSync(path.join(HOME, "MusicTakeOut", "test-open"), "");
  await sleep(4000);
  await pageReady();
}

export function stop() {
  const st = readState();
  for (const pid of [st.pid, st.vitePid]) {
    if (alive(pid)) {
      try {
        execFileSync("taskkill", ["/PID", String(pid), "/T", "/F"], { stdio: "ignore" });
      } catch {}
    }
  }
  writeState({});
}

/** テストの設定・機器・ライブラリを全部消す（アプリは止める）。 */
export function reset() {
  stop();
  // 止めた直後は WebView2 がまだファイルをつかんでいることがあるので、少し待ってやり直す。
  for (const d of [HOME, DEVICES, LIBRARY, BIN]) {
    for (let i = 0; ; i++) {
      try {
        fs.rmSync(d, { recursive: true, force: true });
        break;
      } catch (e) {
        if (i >= 40) throw e;
        Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 250);
      }
    }
  }
}

// ---- 画面（CDP） ----

let conn = null;
async function cdp() {
  if (conn && conn.ws.readyState === 1) return conn;
  const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
  const page = list.find((t) => t.type === "page");
  if (!page) throw new Error("アプリの画面が見つかりません");
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((res, rej) => {
    ws.onopen = res;
    ws.onerror = () => rej(new Error("画面につなげません"));
  });
  const waits = new Map();
  let id = 0;
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    const w = waits.get(msg.id);
    if (w) {
      waits.delete(msg.id);
      msg.error ? w.rej(new Error(msg.error.message)) : w.res(msg.result);
    } else if (msg.method) {
      for (const fn of listeners.get(msg.method) ?? []) fn(msg.params);
    }
  };
  const listeners = new Map();
  ws.onclose = () => {
    for (const w of waits.values()) w.rej(new Error("画面との接続が切れました（再読み込みか、アプリが止まった）"));
    waits.clear();
    conn = null;
  };
  conn = {
    ws,
    /** CDP の知らせを受ける。やめる関数を返す。 */
    on: (method, fn) => {
      if (!listeners.has(method)) listeners.set(method, new Set());
      listeners.get(method).add(fn);
      return () => listeners.get(method).delete(fn);
    },
    send: (method, params = {}) =>
      new Promise((res, rej) => {
        const n = ++id;
        waits.set(n, { res, rej });
        ws.send(JSON.stringify({ id: n, method, params }));
      }),
  };
  return conn;
}

export function close() {
  conn?.ws.close();
  conn = null;
}

/** 画面で JavaScript を動かし、値を返す（Promise は待つ）。`mto` の手助け（下の HELPERS）が使える。 */
export async function evaluate(expr) {
  const c = await cdp();
  const r = await c.send("Runtime.evaluate", {
    expression: `(async () => { ${HELPERS}; return (${expr}); })()`,
    awaitPromise: true,
    returnByValue: true,
  });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}

/** 画面を PNG で保存する。 */
export async function screenshot(file) {
  const c = await cdp();
  const r = await c.send("Page.captureScreenshot", { format: "png" });
  fs.mkdirSync(path.dirname(path.resolve(file)), { recursive: true });
  fs.writeFileSync(file, Buffer.from(r.data, "base64"));
  return path.resolve(file);
}

/**
 * 画面を録画する（CDP の screencast）。画面が変わるたびに 1 コマを dir に保存する。
 * 返す関数を呼ぶと止まり、コマの数と、それぞれの時刻（録画を始めてからのミリ秒）を返す。
 * 動きの途中を 1 コマずつ確かめるのに使う（sheet で並べて 1 枚にできる）。
 */
export async function record(dir) {
  const c = await cdp();
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  const times = [];
  let t0 = null;
  const off = c.on("Page.screencastFrame", (p) => {
    const ts = p.metadata.timestamp * 1000;
    if (t0 === null) t0 = ts;
    fs.writeFileSync(path.join(dir, `f${String(times.length).padStart(4, "0")}.jpg`), Buffer.from(p.data, "base64"));
    times.push(Math.round(ts - t0));
    c.send("Page.screencastFrameAck", { sessionId: p.sessionId }).catch(() => {});
  });
  await c.send("Page.startScreencast", { format: "jpeg", quality: 85, everyNthFrame: 1 });
  return async () => {
    await c.send("Page.stopScreencast");
    await sleep(100);
    off();
    fs.writeFileSync(path.join(dir, "times.json"), JSON.stringify(times));
    return { frames: times.length, times };
  };
}

/**
 * 録画のコマを並べて 1 枚の絵にする（コマ送りの代わり）。from〜to ミリ秒の間から最大 count コマを等間隔に選ぶ。
 * crop は [x, y, w, h]（画面の一部だけ見るとき）。左上から右へ、時刻の順に並ぶ。
 */
export function sheet(dir, out, { from = 0, to = Infinity, count = 12, cols = 4, width = 480, crop = null } = {}) {
  const times = JSON.parse(fs.readFileSync(path.join(dir, "times.json"), "utf8"));
  const idx = times.map((t, i) => [t, i]).filter(([t]) => t >= from && t <= to).map(([, i]) => i);
  const pick = idx.length <= count ? idx : Array.from({ length: count }, (_, k) => idx[Math.round((k * (idx.length - 1)) / (count - 1))]);
  const tmp = path.join(dir, "sheet");
  fs.rmSync(tmp, { recursive: true, force: true });
  fs.mkdirSync(tmp);
  pick.forEach((i, k) => fs.copyFileSync(path.join(dir, `f${String(i).padStart(4, "0")}.jpg`), path.join(tmp, `s${String(k).padStart(3, "0")}.jpg`)));
  const rows = Math.ceil(pick.length / cols);
  const vf = [crop ? `crop=${crop[2]}:${crop[3]}:${crop[0]}:${crop[1]}` : null, `scale=${width}:-1`, "pad=iw+8:ih+8:4:4:white", `tile=${cols}x${rows}`].filter(Boolean).join(",");
  ff(["-y", "-loglevel", "error", "-framerate", "1", "-i", path.join(tmp, "s%03d.jpg"), "-vf", vf, "-frames:v", "1", out]);
  return pick.map((i) => times[i]);
}

/** 本物のマウス操作（CDP の Input）。ドラッグなど、ポインターの動きが要るときに使う。 */
export async function mouse(type, x, y, buttons = 0) {
  const c = await cdp();
  await c.send("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" ? "none" : "left", buttons, clickCount: type === "mouseMoved" ? 0 : 1 });
}

/** 本物の右クリック。 */
export async function rightClick(q) {
  const p = await evaluate(`mto.center(${js(q)})`);
  const c = await cdp();
  await mouse("mouseMoved", p.x, p.y);
  for (const type of ["mousePressed", "mouseReleased"]) await c.send("Input.dispatchMouseEvent", { type, x: p.x, y: p.y, button: "right", buttons: type === "mousePressed" ? 2 : 0, clickCount: 1 });
}

/** 本物のダブルクリック。 */
export async function doubleClick(q) {
  const p = await evaluate(`mto.center(${js(q)})`);
  const c = await cdp();
  await mouse("mouseMoved", p.x, p.y);
  for (const clickCount of [1, 2])
    for (const type of ["mousePressed", "mouseReleased"]) await c.send("Input.dispatchMouseEvent", { type, x: p.x, y: p.y, button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount });
}

/** 本物のキー（Tab・Escape・Enter・矢印など）。shift で Shift を押しながら。 */
export async function press(key, { shift = false } = {}) {
  const codes = { Tab: 9, Enter: 13, Escape: 27, " ": 32, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40 };
  const c = await cdp();
  const base = { key, code: key === " " ? "Space" : key, windowsVirtualKeyCode: codes[key] ?? 0, modifiers: shift ? 8 : 0 };
  await c.send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...base });
  if (key === "Enter" || key === " ") await c.send("Input.dispatchKeyEvent", { type: "char", text: key === "Enter" ? "\r" : " ", ...base });
  await c.send("Input.dispatchKeyEvent", { type: "keyUp", ...base });
}

/** 要素 a から要素 b へドラッグする（どちらも mto.find に渡す文字か CSS セレクター）。 */
export async function drag(a, b) {
  const p = await evaluate(`mto.center(${js(a)})`);
  const q = await evaluate(`mto.center(${js(b)})`);
  await mouse("mouseMoved", p.x, p.y);
  await mouse("mousePressed", p.x, p.y, 1);
  for (let i = 1; i <= 10; i++) {
    await mouse("mouseMoved", p.x + ((q.x - p.x) * i) / 10, p.y + ((q.y - p.y) * i) / 10, 1);
    await sleep(16);
  }
  await mouse("mouseReleased", q.x, q.y);
}

/** 条件が真になるまで待つ（既定 10 秒）。 */
export async function waitFor(expr, ms = 10000) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    try {
      last = await evaluate(expr);
      if (last) return last;
    } catch (e) {
      last = String(e);
    }
    await sleep(200);
  }
  throw new Error(`待ちきれませんでした: ${expr}（最後の値: ${js(last)}）`);
}

// 画面の中で使う手助け。`mto.find("同期")` は、見えている文字か aria-label が一致する要素（なければ CSS セレクター）。
const HELPERS = `
const mto = {
  invoke: (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args ?? {}),
  visible: (el) => !!el && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden",
  all(q) {
    const els = [...document.querySelectorAll("button, a, [role=button], [role=menuitem], [role=option], [role=tab], label, input, select, [tabindex], h1, h2, h3, span, div, li")];
    const name = (el) => (el.getAttribute("aria-label") || el.innerText || "").trim();
    let hit = els.filter((el) => mto.visible(el) && name(el) === q);
    if (!hit.length) { try { hit = [...document.querySelectorAll(q)].filter(mto.visible); } catch {} }
    // いちばん内側（子に同じ一致を持たないもの）を返す。
    return hit.filter((el) => !hit.some((o) => o !== el && el.contains(o)));
  },
  find(q) { const el = mto.all(q)[0]; if (!el) throw new Error("見つかりません: " + q); return el; },
  click(q) { const el = mto.find(q); el.scrollIntoView({ block: "center" }); el.click(); return true; },
  center(q) { const el = mto.find(q); el.scrollIntoView({ block: "center" }); const r = el.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; },
  text(q) { return q ? mto.find(q).innerText : document.body.innerText; },
  has(q) { return mto.all(q).length > 0; },
  type(q, s) { const el = mto.find(q); const set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value").set; set.call(el, s); el.dispatchEvent(new Event("input", { bubbles: true })); return true; },
  /** 選ぶ欄（aria-label が label の c-select）を開いて、text の選択肢を選ぶ。 */
  async choose(label, text) {
    const b = [...document.querySelectorAll("button[aria-haspopup=listbox]")].find((x) => x.getAttribute("aria-label") === label && mto.visible(x));
    if (!b) throw new Error("選ぶ欄が見つかりません: " + label);
    b.click();
    await new Promise((r) => setTimeout(r, 50));
    const o = [...b.parentElement.querySelectorAll("[role=option]")].find((x) => x.innerText.trim() === text);
    if (!o) throw new Error("選択肢が見つかりません: " + text);
    o.click();
    return true;
  },
  key(k, o = {}) { (document.activeElement || document.body).dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, ...o })); return true; },
}`;

// ---- コマンドライン ----

const commands = {
  async start(...a) {
    const s = await start({ fresh: a.includes("--fresh") });
    console.log(JSON.stringify(s));
  },
  stop: () => stop(),
  reset: () => reset(),
  async restart(...a) {
    stop();
    await sleep(500);
    console.log(JSON.stringify(await start({ fresh: a.includes("--fresh") })));
  },
  songs: () => console.log(makeSongs()),
  plug: (name, cap) => console.log(plug(name, cap ? Number(cap) : undefined)),
  unplug: (name) => unplug(name),
  files: (name) => console.log(deviceFiles(name).join("\n")),
  notifications: () => console.log(notifications().map((n) => n.join(" | ")).join("\n")),
  async eval(...expr) {
    console.log(JSON.stringify(await evaluate(expr.join(" ")), null, 2));
  },
  async click(q) {
    await evaluate(`mto.click(${js(q)})`);
  },
  async text(q) {
    console.log(await evaluate(`mto.text(${js(q ?? "")})`));
  },
  async shot(file = path.join(ROOT, "shot.png")) {
    console.log(await screenshot(file));
  },
  async drag(a, b) {
    await drag(a, b);
  },
  async run(file, ...rest) {
    const mod = await import(new URL(`file:///${path.resolve(file).replace(/\\/g, "/")}`));
    await mod.default(api, ...rest);
  },
  /** scenarios の中のシナリオを全部（名前を渡せばそれだけ）流し、結果をまとめる。終わったらアプリを止める。 */
  async test(...names) {
    const dir = path.join(here, "scenarios");
    const all = fs.readdirSync(dir).filter((f) => f.endsWith(".mjs") && f !== "lib.mjs" && !f.startsWith("_")).map((f) => f.replace(/\.mjs$/, ""));
    const pick = names.length ? all.filter((n) => names.includes(n)) : all;
    const results = [];
    for (const n of pick) {
      console.log(`\n## ${n}`);
      const t0 = Date.now();
      try {
        const mod = await import(new URL(`file:///${path.join(dir, `${n}.mjs`).replace(/\\/g, "/")}`));
        await mod.default(api);
        results.push([n, "ok", Date.now() - t0]);
      } catch (e) {
        console.log(e.message ?? e);
        await screenshot(path.join(ROOT, "shots", `fail-${n}.png`)).catch(() => {});
        results.push([n, "失敗", Date.now() - t0]);
      }
      close();
    }
    stop();
    console.log("\n## 結果");
    for (const [n, r, ms] of results) console.log(`${r === "ok" ? "ok  " : "失敗"} ${n} (${(ms / 1000).toFixed(1)} s)`);
    if (results.some(([, r]) => r !== "ok")) process.exitCode = 1;
  },
  log: () => console.log(fs.existsSync(path.join(ROOT, "app.log")) ? fs.readFileSync(path.join(ROOT, "app.log"), "utf8") : ""),
};

/** シナリオ（scenarios/*.mjs）に渡すもの。 */
export const api = { start, stop, reopen, reset, makeSongs, plug, unplug, deviceFiles, notifications, evaluate, screenshot, record, sheet, drag, rightClick, doubleClick, press, mouse, waitFor, sleep, ROOT, DEVICES, LIBRARY, HOME, LIBRARY_DEFAULT: DEFAULT_ALBUMS };

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [cmd, ...args] = process.argv.slice(2);
  const f = commands[cmd];
  if (!f) {
    console.log(`使い方: node tools/e2e/mto.mjs <${Object.keys(commands).join(" | ")}> …`);
    process.exit(cmd ? 1 : 0);
  }
  try {
    await f(...args);
    close();
  } catch (e) {
    close();
    console.error(e.message ?? e);
    process.exit(1);
  }
}
