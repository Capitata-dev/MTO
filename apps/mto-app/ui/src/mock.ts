// ブラウザー（localhost の開発サーバー）で開いたときに、Rust 側の代わりに返す見本のデータ。
// Tauri の中では読まれない。URL の後ろに付けると場面を変えられる：
//   ?lib=0   ライブラリのフォルダーをまだ選んでいない
//   ?dev=0   機器をつないでいない      ?dev=2  2台つないでいる
//   ?cd=1    CD が入っている
//   ?play=0  何も再生していない
//   ?new=1   ライブラリのフォルダーに曲が増えた（増えた曲の確認）
import type {
  BackgroundSettings,
  AlbumDetail, AlbumView, CdDriveView, DeviceSettings, DeviceStatus, DeviceView, DiscView, LibraryView,
  Outcome, PlayerView, PlaylistSummary, PropsView, QueueView, Settings, SongPage, SongRow, SyncEvent, RipEvent,
} from "./api";
import type { UnlistenFn } from "./host";
import type { SyncState } from "./SyncView";

const q = new URLSearchParams(location.search);
const flag = (k: string, d: string) => q.get(k) ?? d;

// キャンバスの見本と同じアルバム。[タイトル, アーティスト, 年, ジャンル, 色1, 色2, 色3]
const RAW0: [string, string, string, string, string, string, string][] = [
  ["86 -エイティシックス- オリジナル・サウンドトラック [Disc 1]", "Various Artists", "2021", "Soundtrack", "#2b3a4a", "#0f1820", "#6b2f2a"],
  ["86 -エイティシックス- オリジナル・サウンドトラック [Disc 2]", "Various Artists", "2021", "Soundtrack", "#3a4656", "#121820", "#8a7a5a"],
  ["夜明けの手前", "Hikari", "2024", "J-Pop", "#e7c9a9", "#a3647a", "#3b2847"],
  ["Glass Harbor", "Mira Sato", "2023", "Ambient", "#cfe3ea", "#6f97a8", "#1f3340"],
  ["群青の街", "Aoi", "2022", "J-Pop", "#1c2b6b", "#0c1233", "#e2b04a"],
  ["Slow Signal", "North Pier", "2020", "Post-Rock", "#3a3d42", "#303236", "#3a3d42"],
  ["Field Notes", "Kanna", "2023", "Folk", "#b9c49a", "#6c7a4a", "#2e3524"],
  ["Petals", "Sora", "2024", "J-Pop", "#f39bcb", "#a14f7f", "#6b2c50"],
  ["Low Tide", "Ren", "2022", "Electronic", "#7FD4F5", "#3b8aa8", "#1d4a5c"],
  ["Monochrome", "Mio", "2019", "Jazz", "#c9ced6", "#8a8f97", "#4f535a"],
  ["Amber", "Aoi", "2021", "J-Pop", "#d9a26b", "#8a5530", "#3a2414"],
  ["Violet Hour", "Sora", "2023", "J-Pop", "#a79bf3", "#5b4fa8", "#2a2350"],
  ["Sunday Paper", "Mio", "2023", "Jazz", "#e8d9a0", "#b59a52", "#5a4a22"],
  ["Green Room", "Kanna", "2021", "Folk", "#9fd0b0", "#4f8a66", "#1f3a2a"],
  ["Coral", "Hikari", "2025", "J-Pop", "#f0a58a", "#c26a55", "#5a2a24"],
];
// ?shots=1 は、README の画面の画像用。実在の作品名を出さない。
const RAW = flag("shots", "0") === "1"
  ? RAW0.map((r, i): typeof r => (i < 2 ? [`ことばの庭 オリジナル・サウンドトラック [Disc ${i + 1}]`, ...r.slice(1)] as typeof r : r))
  : RAW0;
const SONGS = ["はじまりの音", "夜の手紙", "白い朝", "遠い灯", "ひかりの方へ", "水面", "風の通り道", "しずかな部屋", "群青", "おわりの歌", "Harbor Lights", "Paper Planes"];
const DAY = 86_400_000;
const now = Date.now();

const albums: AlbumView[] = RAW.map(([title, artist, year, genre], i) => {
  const tracks = 8 + ((i * 5) % 6);
  return {
    key: `album-${i}`, title, artist, year, genre, tracks,
    bytes: tracks * 38_000_000,
    added: Math.floor((now - (i < 4 ? i * 5 * DAY : (30 + i * 20) * DAY)) / 1000),
    duration_ms: tracks * 248_000,
  };
});
const colors = new Map(RAW.map((r, i) => [`album-${i}`, [r[4], r[5], r[6]]]));

function trackList(a: AlbumView) {
  return Array.from({ length: a.tracks }, (_, n) => ({
    id: `${a.key}-t${n + 1}`, no: n + 1, disc: 1,
    title: SONGS[(n + a.title.length) % SONGS.length] + (n >= SONGS.length ? ` ${n}` : ""),
    artist: a.artist, duration_ms: 180_000 + ((n * 37_000) % 140_000), format: "FLAC",
  }));
}
const songRows: SongRow[] = albums.flatMap((a) =>
  trackList(a).map((t) => ({
    id: t.id, title: t.title, artist: a.artist, album: a.title, album_key: a.key, no: t.no, disc: 1,
    duration_ms: t.duration_ms, year: a.year, genre: a.genre, composer: null, added: a.added, format: "FLAC",
  })),
);

function cover(c: string[]): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="300"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${c[0]}"/><stop offset="0.55" stop-color="${c[1]}"/><stop offset="1" stop-color="${c[2]}"/></linearGradient></defs><rect width="300" height="300" fill="url(#g)"/></svg>`;
  return `data:image/svg+xml;base64,${btoa(svg)}`;
}

const m0: DeviceSettings = {
  name: "M0 Pro", kind: "dap", preset: "flac", music_dir: "F:\\Music", info_encoding: "utf8", layout: "artist-album",
  scope: { kind: "albums", albums: ["album-0", "album-1", "album-2", "album-3", "album-5", "album-6", "album-8"] },
  playlists: ["auto-0", "auto-1"],
  songs: [songRows[2].id, songRows[20].id, songRows[41].id],
  on_connect: "show", last_sync: { at: now - 3 * 3_600_000, copied: 92, failed: 0 }, last_seen: null,
};
const pixel: DeviceSettings = {
  name: "Pixel 7a", kind: "android", preset: "opus", music_dir: "Music", info_encoding: "utf8", layout: "artist-album",
  scope: { kind: "albums", albums: ["album-2", "album-4", "album-7"] }, on_connect: "show", last_sync: null, last_seen: null,
};
let settings: Settings = {
  library: flag("lib", "1") === "0" ? null : "D:\\Music",
  library_extra: ["E:\\Hi-Res"],
  ffmpeg: null,
  devices: { m0: m0, px: pixel },
  ignored: ["nw-a306"],
  ignored_names: { "nw-a306": "NW-A306" },
  cd: { dir: "D:\\Music", format: "flac", lookup: true, covers: true },
  notify: { connect: true, sync_done: true },
  cache: { enabled: true, max_gb: 4 },
};

function devices(): DeviceView[] {
  const d = flag("dev", "1");
  if (d === "0") return [];
  const list: DeviceView[] = [{
    id: "m0", connected: true, settings: settings.devices.m0,
    info: { target: "F:\\", stable_id: "m0", transport: "drive", device_name: "M0 Pro", storage_name: "Linux File-CD Gadget", total_bytes: 255.9e9, free_bytes: 76.1e9 },
  }];
  if (d === "2") list.push({
    id: "px", connected: true, settings: settings.devices.px,
    info: { target: "mtp:pixel", stable_id: "px", transport: "mtp", device_name: "Pixel 7a", storage_name: "内部共有ストレージ", total_bytes: 128e9, free_bytes: 41.2e9 },
  });
  // ?dev=3 で、まだ登録していない MTP の Android（新しい機器の登録に MTO Link の入口が出る）。
  if (d === "3") list.push({
    id: null, connected: true, settings: null,
    info: { target: "mtp:\\\\?\\usb#vid_0fce&pid_01c0#cb5a1z2x3y#{6ac27878-a6fa-4155-ba85-f98f491d4f33}|s1", stable_id: "mtp:z3", transport: "mtp", device_name: "Xperia Z3", storage_name: "内部ストレージ", total_bytes: 32e9, free_bytes: 11.4e9 },
  });
  return list;
}

function status(): DeviceStatus {
  const inScope = new Set(m0.scope.kind === "albums" ? m0.scope.albums : []);
  const album_states: DeviceStatus["album_states"] = {};
  for (const a of albums) album_states[a.key] = inScope.has(a.key) ? (a.key === "album-8" ? "add" : "in") : "out";
  return {
    total_bytes: 255.9e9, free_bytes: 76.1e9, mto_bytes: 31.2e9, mto_tracks: 162, other_bytes: 148.6e9,
    next_tracks: 6, next_bytes: 312e6, to_encode: 2, conflicts: [], orphans: 0, album_states,
    remove_tracks: 2, remove_bytes: 18e6,
    removing: [{ title: "Harbor Lights", artist: "North Pier", album_key: albums[5]?.key ?? "" }, { title: "Gray Morning", artist: "Mio", album_key: albums[9]?.key ?? "" }],
    adding: Object.entries(album_states).filter(([, v]) => v === "add").map(([k], i) => ({ album_key: k, songs: 3, convert: i === 0 ? "FLAC" : null })), ffmpeg_missing: flag("ffmpeg", "1") === "0" ? "not found" : null,
  };
}

let player: PlayerView | null = flag("play", "1") === "0" ? null : {
  id: "album-2-t1", title: songRows.find((x) => x.id === "album-2-t1")!.title, artist: "Hikari", album_key: "album-2",
  pos_ms: 72_000, len_ms: songRows.find((x) => x.id === "album-2-t1")!.duration_ms, playing: true, shuffle: true, repeat: "all", volume: 0.8,
  codec: "FLAC", rate: 96_000, bits: 24,
};
// 再生待ち：今の曲（0 番目）、次に再生で入れた 1 曲、アルバムの残り。
let queue: { id: string; next: boolean }[] = [
  { id: "album-2-t1", next: false },
  { id: "album-4-t3", next: true },
  ...["album-2-t2", "album-2-t3", "album-2-t4", "album-2-t5", "album-2-t6", "album-2-t7", "album-2-t8"].map((id) => ({ id, next: false })),
];
let queuePos = 0;
function queueView(): QueueView {
  return {
    current: player ? queuePos : null,
    items: queue.map(({ id, next }) => {
      const s = songRows.find((x) => x.id === id)!;
      return { id, title: s.title, artist: s.artist, album_key: s.album_key, len_ms: s.duration_ms, next };
    }),
    autoplay: songRows.filter((r) => !queue.some((q) => q.id === r.id)).slice(0, 5).map((s) => ({ id: s.id, title: s.title, artist: s.artist, album_key: s.album_key, len_ms: s.duration_ms, next: false })),
  };
}

const playlists: PlaylistSummary[] = [
  ["ドライブ", 24], ["夜に聴く", 31], ["作業用", 58], ["86 名場面", 12], ["朝", 17], ["雨の日", 20],
].map(([name, n], i) => ({
  id: `pl-${i}`, name: name as string, rule: null, size: null, refresh: null, exclude_previous: null,
  tracks: n as number, duration_ms: (n as number) * 230_000, album_keys: albums.slice(i, i + 4).map((a) => a.key),
  created: now - (40 - i) * DAY, updated: now - i * DAY,
}));
playlists.push({
  id: "auto-0", name: "久しぶりの曲", rule: { kind: "forgotten", days: 180 }, size: 50, refresh: "on-connect", exclude_previous: true,
  tracks: 50, duration_ms: 50 * 240_000, album_keys: ["album-10", "album-11", "album-12", "album-13"], created: now - 20 * DAY, updated: now - DAY,
});
playlists.push({
  id: "auto-1", name: "ランダム", rule: { kind: "random" }, size: 200, refresh: "daily", exclude_previous: false,
  tracks: 200, duration_ms: 200 * 240_000, album_keys: ["album-3", "album-7", "album-9", "album-1"], created: now - 9 * DAY, updated: now - DAY,
});
playlists.push({
  id: "auto-2", name: "最近の曲", rule: { kind: "recent" }, size: 30, refresh: "manual", exclude_previous: false,
  tracks: 30, duration_ms: 30 * 240_000, album_keys: ["album-0", "album-2", "album-4", "album-6"], created: now - 5 * DAY, updated: now - DAY,
});

// 見本の CD。トレーを閉じるたびに次の盤になる：見つかる盤 / MusicBrainz にない盤 / 取り込み済みの盤 / 3曲目が読めない盤。
const DISCS: [string, string | null, string, number][] = [["Coral", "Hikari", "ok", 8], ["", null, "unknown", 6], ["Petals", "Sora", "existing", 7], ["Field Notes", "Kanna", "scratch", 6]];
function makeDisc(i: number): DiscView {
  const [title, artist, kind, n] = DISCS[i % DISCS.length];
  const nums = Array.from({ length: n }, (_, k) => k + 1);
  return {
    state: "ready", drive: "E:", product: "HL-DT-ST DVDRAM", disc_id: `mock-disc-${i}`,
    tracks: nums.map((k) => ({ number: k, seconds: 200 + k * 13 })),
    total_seconds: nums.reduce((s, k) => s + 200 + k * 13, 0),
    releases: artist ? [{
      release_id: `${flag("cddb", "0") === "1" ? "cddb:misc/" : "rel-"}${i}`, title, artist, date: "2025", country: "JP", exact: true, disc_number: 1, disc_total: 1,
      tracks: nums.map((k) => ({ number: k, title: SONGS[(k + i) % SONGS.length], artist })),
      folder: `D:\Music\${artist}\${title}`, existing: kind === "existing" ? nums : [],
    }] : [],
    unknown_folder: "D:\Music\Unknown Artist\Unknown Album", unknown_existing: [], lookup_error: null,
  };
}
// ?cddb=1 で、CDDB サーバーの候補にする。
// ?cd=1 で 1 枚目、?cd=4 で読めない曲のある盤から始める。
let discNo = Math.max(0, Number(flag("cd", "0")) - 1);
let trayOpen = false;
let disc: DiscView = flag("cd", "0") !== "0" ? makeDisc(discNo) : { state: "no-disc" };
let scratchTries = 0;

// ---- イベント ----
type Handler = (e: { payload: unknown }) => void;
const handlers = new Map<string, Set<Handler>>();
function emit(event: string, payload: unknown) {
  handlers.get(event)?.forEach((h) => h({ payload }));
}
export async function mockListen<T>(event: string, f: (e: { payload: T }) => void): Promise<UnlistenFn> {
  const set = handlers.get(event) ?? new Set<Handler>();
  handlers.set(event, set);
  set.add(f as Handler);
  return () => set.delete(f as Handler);
}
// ?pair=1 で、MTO Link とペアにするダイアログを見る（3 秒後に 1 回違える）。
if (new URLSearchParams(location.search).has("pair")) {
  const v = { serial: "0123456789ABCDEF", name: "Pixel 7a", code: "482913", wrong: 0 };
  setTimeout(() => emit("aoa-pair", v), 800);
  setTimeout(() => emit("aoa-pair", { ...v, wrong: 1 }), 3000);
}
setInterval(() => {
  if (!player?.playing) return;
  player = { ...player, pos_ms: (player.pos_ms + 250) % player.len_ms };
  emit("player", player);
}, 250);

let syncCancel = false;
/** 裏側が持っている同期の様子（bg_state で画面に渡す）。 */
let bgSync: SyncState | null = null;
let aoaDecide = 0;
async function runSync(now = false): Promise<Outcome> {
  const rows = albums.filter((a) => a.key === "album-8" || a.key === "album-4").map((a) => ({ key: a.key, title: a.title, artist: a.artist, tracks: 3, convert: a.key === "album-4" ? "FLAC" : null }));
  const total = 6;
  syncCancel = false;
  // ?aoa=1 で、MTO Link のスマホの同期の前の待ち（5 秒）を見る。
  if (flag("aoa", "0") === "1") {
    aoaDecide = now ? 1 : 0;
    for (let left = 5000; left > 0; left -= 250) {
      if (aoaDecide === 2 || syncCancel) {
        emit("sync", { kind: "waiting", wait: { state: "skipped" } } satisfies SyncEvent);
        return { copied: 0, adopted: 0, encoded: 0, replaced: 0, bytes: 0, failed: [], cancelled: false, skipped: true, disconnected: false, free_bytes: null } as Outcome;
      }
      if (aoaDecide === 1) break;
      emit("sync", { kind: "waiting", wait: { state: "waiting", left_ms: left } } satisfies SyncEvent);
      await wait(250);
    }
  }
  emit("sync", { kind: "started", albums: rows, total_tracks: total, total_bytes: 312e6 } satisfies SyncEvent);
  for (let i = 0; i < total && !syncCancel; i++) {
    const a = rows[i < 3 ? 0 : 1];
    emit("sync", { kind: "track", index: i, total, album: a.key, title: SONGS[i], bytes: 52e6 } satisfies SyncEvent);
    for (let k = 1; k <= 5; k++) {
      await wait(160);
      emit("sync", { kind: "bytes", done: (i + k / 5) * 52e6 } satisfies SyncEvent);
    }
    emit("sync", { kind: "finished", index: i, total, album: a.key, ok: true, error: null } satisfies SyncEvent);
  }
  // ?fail=songs / cut / full で、うまくいかなかったときを見る。
  const fail = flag("fail", "");
  if (fail === "full") throw "os error 112";
  const failed = fail === "songs" ? [{ album: "群青の街", title: "夜の手紙", reason: "encode", detail: "ffmpeg exited with 1" }, { album: "Low Tide", title: "水面", reason: "read", detail: "read error" }] : [];
  return { copied: syncCancel ? 2 : total - failed.length, adopted: 0, encoded: 3, replaced: 0, bytes: 312e6, failed, cancelled: syncCancel, disconnected: fail === "cut", free_bytes: 75.8e9 } as Outcome;
}
let ripCancel = false;
async function runRip(tracks: number[]) {
  ripCancel = false;
  const done: number[] = [];
  const scratched = disc.state === "ready" && DISCS[Number(disc.disc_id.split("-").pop()) % DISCS.length][2] === "scratch";
  for (const n of tracks) {
    if (ripCancel) break;
    emit("rip", { kind: "track", number: n } satisfies RipEvent);
    for (let k = 1; k <= 8; k++) {
      await wait(120);
      emit("rip", { kind: "progress", number: n, ratio: k / 8 } satisfies RipEvent);
      if (scratched && n === 3 && k === 4 && scratchTries < 9) {
        scratchTries++;
        return { done, cancelled: false, unreadable: { track: 3, seconds: 92 } };
      }
    }
    emit("rip", { kind: "done", number: n, existed: false } satisfies RipEvent);
    done.push(n);
  }
  return { done, cancelled: ripCancel, unreadable: null };
}
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

// ---- コマンド ----
function albumDetail(key: string): AlbumDetail {
  const a = albums.find((x) => x.key === key) ?? albums[0];
  return { formats: ["FLAC 96 kHz / 24 bit"], location: `D:\\Music\\${a.artist}\\${a.title}`, tracks: trackList(a) };
}
function props(album: string | null): PropsView {
  const a = albums.find((x) => x.key === album) ?? albums[2];
  return {
    values: { title: a.title, artist: a.artist, album: a.title, year: a.year ?? "", genre: a.genre ?? "" }, mixed: [], count: a.tracks, editable: true,
    file: { path: `D:\\Music\\${a.artist}\\${a.title}`, format: "FLAC", channels: 2, bitrate_kbps: 2304, duration_ms: a.duration_ms, size: a.bytes, modified: a.added },
    album_key: a.key,
  };
}

const favs = new Set<string>();

// ---- 増えた曲（?new=1） ----
type NewSt = "pending" | "ok" | "added" | "review";
const keyOf = (title: string) => albums.find((x) => x.title === title)?.key ?? title;
let mbFailed = 0;
let newAlbums: { folder: string; title: string; artist: string | null; songs: number; status: NewSt; album_key: string }[] =
  flag("new", "0") === "1"
    ? [
        { folder: "Sunday Paper", title: "Sunday Paper", artist: "Mio", songs: 12, status: "pending", album_key: keyOf("Sunday Paper") },
        { folder: "Green Room", title: "Green Room", artist: "Kanna", songs: 14, status: "pending", album_key: keyOf("Field Notes") },
        { folder: "Amber", title: "Amber", artist: "Aoi", songs: 14, status: "pending", album_key: keyOf("Amber") },
        { folder: "新しいフォルダー (3)", title: "新しいフォルダー (3)", artist: null, songs: 12, status: "pending", album_key: "new3" },
      ]
    : [];
const newView = (applied = false) => ({ root: settings.library ?? "", albums: newAlbums, songs: newAlbums.reduce((n, x) => n + x.songs, 0), discs: false, applied });
const MAP = ["Morning Light", "Paper Planes", "Sunday Paper", "Laundry", "Window Seat", "Small Talk", "Coffee Stain", "Late Bus", "Crossword", "Porch Light", "Ink", "Goodnight"];
const LEN = [192, 245, 228, 176, 261, 199, 213, 230, 184, 207, 240, 255];
function candidate(id: string, title: string, artist: string, date: string, country: string, n: number) {
  return {
    release_id: id, title, artist, date, country, track_count: n,
    tracks: Array.from({ length: n }, (_, i) => ({ disc: 1, number: i + 1, title: MAP[i % 12] + (i >= 12 ? " (Bonus)" : ""), artist, length_ms: (LEN[i % 12] + (i === 5 ? 7 : 0) + (id === "c3" && i % 2 ? 20 : 0)) * 1000 })),
  };
}

export async function mockInvoke<T>(cmd: string, a: Record<string, unknown>): Promise<T> {
  await wait(30);
  // ?scan=1 で、読み込み中のカードを見る（6 秒かけて読む）。
  if (cmd === "lookup_new_songs") await wait(1500);
  if (cmd === "review_candidates") await wait(800);
  if (cmd === "device_only_albums") await wait(1200);
  if (cmd === "import_from_device" || cmd === "import_dropped") await wait(1500);
  if (cmd === "load_library" && settings.library && flag("scan", "0") === "1") {
    const total = songRows.length * 40;
    for (let k = 1; k <= 30; k++) {
      await wait(200);
      emit("library-scan", { done: Math.round((total * k) / 30), total, albums: Math.round((albums.length * k) / 30) });
    }
  }
  const r = ((): unknown => {
    switch (cmd) {
      case "set_language": return null;
      case "get_settings": return settings;
      case "set_library": settings = { ...settings, library: a.path as string }; return settings;
      case "set_library_extra": settings = { ...settings, library_extra: a.paths as string[] }; return settings;
      case "set_ffmpeg": settings = { ...settings, ffmpeg: a.path as string | null }; return settings;
      case "set_cd_settings": settings = { ...settings, cd: a.cd as Settings["cd"] }; return settings;
      case "set_notify": settings = { ...settings, notify: a.notify as Settings["notify"] }; return settings;
      case "set_cache": settings = { ...settings, cache: a.cache as Settings["cache"] }; return settings;
      case "cache_size": return 1.3e9;
      case "cache_clear": return 1.3e9;
      case "open_doc": case "reveal": case "props_save": case "playlist_delete": return undefined;
      case "load_library": {
        if (!settings.library) throw "no library";
        if (flag("lib", "1") === "missing") throw "フォルダーが見つかりません: D:\Music";
        return { root: settings.library, songs: songRows.length, albums, unreadable: 0 } satisfies LibraryView;
      }
      case "new_songs": return newView();
      case "lookup_new_songs":
        newAlbums = newAlbums.map((x) => (x.status !== "pending" ? x : { ...x, status: x.artist ? "added" : "review" }));
        return newView(newAlbums.some((x) => x.status === "added"));
      case "review_candidates": return {
        folder: a.folder,
        files: Array.from({ length: 12 }, (_, i) => ({ id: `n/${i}`, file: `Track${String(i + 1).padStart(2, "0")}.flac`, duration_ms: LEN[i] * 1000 })),
        candidates: a.query
          ? [candidate("c4", String(a.query), "Mio", "2023", "JP", 12)]
          : [candidate("c1", "Sunday Paper", "Mio", "2023", "JP", 12), candidate("c2", "Sunday Paper (Deluxe)", "Mio", "2024", "JP", 15), candidate("c3", "Sunday Papers", "Mio Kato", "2019", "US", 10)],
        // ?mbfail=n：最初の n 回の問い合わせは MusicBrainz に断られる。
        ...(Number(flag("mbfail", "0")) > mbFailed++
          ? { lookup_error: "MusicBrainz につながりません: http status: 503", candidates: [] }
          : { lookup_error: null }),
      };
      case "candidate_cover": return cover(a.releaseId === "c3" ? ["#8ab0a0", "#4a6a5a", "#20302a"] : ["#d8c27a", "#9a8040", "#5a4a1a"]);
      case "apply_candidate":
        newAlbums = newAlbums.map((x) => (x.folder === a.folder ? { ...x, status: "added", title: "Sunday Paper", artist: "Mio" } : x));
        return newView();
      case "dismiss_new_songs": newAlbums = []; return undefined;
      case "album_match": return {
        files: Array.from({ length: 12 }, (_, i) => ({ id: `m/${i}`, file: `Track${String(i + 1).padStart(2, "0")}.flac`, duration_ms: LEN[i] * 1000 })),
        candidates: (a.query
          ? [candidate("c4", String(a.query), "Mio", "2023", "JP", 12)]
          : [candidate("c1", "Sunday Paper", "Mio", "2023", "JP", 12), candidate("c2", "Sunday Paper (Deluxe)", "Mio", "2024", "JP", 15)]
        ).map((c) => ({ ...c, folder: `D:\\Music\\${c.artist}\\${c.title}` })),
        lookup_error: null,
      };
      case "album_paste_plan": return {
        files: Array.from({ length: 12 }, (_, i) => ({ id: `m/${i}`, file: `${String(i + 1).padStart(2, "0")} Track ${String(i + 1).padStart(2, "0")}.flac`, duration_ms: LEN[i] * 1000 })),
        folder: (a.titles as string[]).length && a.title && a.artist ? `D:\\Music\\${a.artist}\\${a.title}` : "",
      };
      case "album_apply": case "album_paste_apply": case "set_album_image": return undefined;
      case "cd_search": {
        if (disc.state !== "ready") return [];
        disc = { ...disc, releases: [{
          release_id: "rel-found", title: String(a.query), artist: "Mira Sato", date: "2023", country: "JP", exact: false, disc_number: 1, disc_total: 1,
          tracks: disc.tracks.map((x) => ({ number: x.number, title: SONGS[x.number % SONGS.length], artist: "Mira Sato" })),
          folder: `D:\Music\Mira Sato\${String(a.query)}`, existing: [],
        }, ...disc.releases] };
        return ["rel-found"];
      }
      case "set_scan": settings = { ...settings, scan: a.scan as Settings["scan"] }; return settings;
      case "set_playback": settings = { ...settings, playback: a.playback as Settings["playback"] }; return settings;
      case "charging_phones": return flag("charge", "0") === "1" && !settings.ignored.includes("usb:mock") ? [{ stable_id: "usb:mock", name: "Pixel 7a", serial: "mock", link: (flag("link", "none") as "none"), error: null }] : [];
      case "aoa_decide": aoaDecide = a.go ? 1 : 2; return undefined;
      case "aoa_remember": case "aoa_remember_mtp": case "aoa_setup": case "aoa_pair_cancel": return undefined;
      case "album_cover": { const c = colors.get(a.key as string); return c ? cover(c) : null; }
      case "cd_cover": return cover(["#f0a58a", "#c26a55", "#5a2a24"]);
      case "album_detail": return albumDetail(a.key as string);
      case "album_plan": return {};
      case "list_devices": return devices();
      case "music_dirs": return [{ path: "F:\\Music", songs: 162, preferred: true }];
      case "register_device": return "new";
      case "set_song_included": {
        const d = settings.devices[a.id as string];
        if (d) {
          const rest = (d.songs ?? []).filter((x) => x !== a.song);
          settings = { ...settings, devices: { ...settings.devices, [a.id as string]: { ...d, songs: a.include ? [...rest, a.song as string] : rest } } };
        }
        return settings;
      }
      case "set_device_playlists": {
        const d = settings.devices[a.id as string];
        if (d) settings = { ...settings, devices: { ...settings.devices, [a.id as string]: { ...d, playlists: a.playlists as string[] } } };
        return settings;
      }
      case "set_album_included": {
        const d = settings.devices[a.id as string];
        if (d && d.scope.kind === "albums") {
          const k = a.key as string;
          const albums = a.include ? [...d.scope.albums.filter((x) => x !== k), k] : d.scope.albums.filter((x) => x !== k);
          settings = { ...settings, devices: { ...settings.devices, [a.id as string]: { ...d, scope: { kind: "albums", albums } } } };
        }
        return settings;
      }
      case "ignore_device": settings.ignored = [...settings.ignored, a.stableId as string]; return { ...settings };
      case "device_only_albums":
        return [
          { key: "Music/Lumen/Glass Garden", title: "Glass Garden", artist: "Lumen", songs: 10, bytes: 412e6, format: "FLAC", converted: false, cover: cover(["#9ad0c8", "#4a8a90", "#1a3a40"]) },
          { key: "Music/Aoi Kana/Shiosai", title: "潮騒", artist: "Aoi Kana", songs: 8, bytes: 92e6, format: "MP3 320 kbps", converted: true, cover: cover(["#e8b0a0", "#a06a70", "#402a3a"]) },
          { key: "Music/Unknown/Rec 2019", title: "Rec 2019", artist: "不明なアーティスト", songs: 4, bytes: 38e6, format: "AAC", converted: false, cover: null },
        ];
      case "import_from_device": return settings;
      case "update_device": case "set_scope": case "unignore_device": case "remove_device": return settings;
      case "device_status": return status();
      case "estimate_presets": return { original: 31.2e9, flac: 24.8e9, mp3: 6.1e9, opus: 3.9e9 };
      case "start_sync": return runSync(!!a.now);
      // 裏側の見張り（background.rs）の代わり：起動したら一覧を送り、つながっている機器の欄を出す。
      case "bg_state":
        setTimeout(() => {
          const ds = devices();
          emit("bg", { kind: "devices", devices: ds });
          const d = ds.find((x) => x.connected && x.settings);
          if (d?.id) emit("bg", { kind: "show", key: d.id, preview: d.settings?.on_connect !== "auto" });
        }, 50);
        return { sync: bgSync, queue: [], pending: [] };
      case "bg_sync": {
        const d = devices().find((x) => (x.id ?? x.info?.target) === a.key);
        const carry = a.resume && bgSync?.deviceKey === a.key ? bgSync : null;
        bgSync = {
          deviceKey: String(a.key), deviceName: d?.settings?.name ?? "", albums: [], totalTracks: carry?.totalTracks ?? 0, totalBytes: carry?.totalBytes ?? 0,
          index: 0, finished: carry?.okCount ?? 0, okCount: carry?.okCount ?? 0, bytesDone: carry?.bytesDone ?? 0, curBytes: 0, doneByAlbum: {},
          currentAlbum: null, currentTitle: null, encoding: null, outcome: null, error: null, endedAt: null, carriedOk: carry?.okCount ?? 0, carriedBytes: carry?.bytesDone ?? 0,
        };
        emit("bg", { kind: "sync", sync: bgSync, queue: [] });
        runSync(!!a.now).then(
          (o) => (bgSync = bgSync && { ...bgSync, outcome: o, endedAt: Date.now() / 1000 }),
          (e) => (bgSync = bgSync && { ...bgSync, error: String(e), endedAt: Date.now() / 1000 }),
        ).then(() => emit("bg", { kind: "sync", sync: bgSync, queue: [] }));
        return undefined;
      }
      case "bg_close_sync": bgSync = null; return undefined;
      case "bg_unqueue": case "bg_ui_busy": return undefined;
      case "set_background": settings = { ...settings, background: a.background as BackgroundSettings }; return settings;
      case "cancel_sync": syncCancel = true; return undefined;
      case "ffmpeg_info": return { path: "C:\\Program Files\\Music Take-Out\\ffmpeg.exe", version: "7.1", is_gpl: false };
      case "app_version": return "0.1.0";
      case "cd_drives": return [{ drive: "E:", name: "HL-DT-ST DVDRAM" }] satisfies CdDriveView[];
      case "cd_info": return disc;
      case "cd_rip": return runRip(a.tracks as number[]);
      case "cd_cancel": ripCancel = true; return undefined;
      case "cd_tray": return trayOpen;
      case "cd_toggle_tray":
        trayOpen = !trayOpen;
        if (trayOpen) {
          disc = { state: "no-disc" };
          // 見本では、開いて 4 秒後に次の盤を入れて閉じたことにする。
          setTimeout(() => { trayOpen = false; disc = makeDisc(++discNo); }, 4000);
        } else disc = makeDisc(++discNo);
        return trayOpen;
      case "props_read": return props(a.album as string | null);
      case "playlists_list": return playlists;
      case "library_songs": return { total: songRows.length, duration_ms: songRows.reduce((s, x) => s + x.duration_ms, 0), songs: songRows } satisfies SongPage;
      case "playlist_tracks": return songRows.slice(0, 24);
      case "playlist_preview": return { tracks: 50, duration_ms: 50 * 240_000, songs: songRows.slice(0, 12) };
      case "playlist_create": case "playlist_add": case "playlist_set_tracks": case "playlist_rename":
      case "playlist_create_auto": case "playlist_update_auto": case "playlist_refresh":
        return playlists[0];
      case "player_state": return player;
      case "player_restore": return player;
      case "import_dropped": return { added: (a.paths as string[]).length * 4, already: 0 };
      case "eject_device": return undefined;
      case "delete_songs": return ((a.albums as string[]).length + (a.ids as string[]).length);
      case "player_queue": return queueView();
      case "player_queue_remove": {
        const i = a.index as number;
        if (i !== queuePos && i < queue.length) {
          queue.splice(i, 1);
          if (i < queuePos) queuePos--;
        }
        return queueView();
      }
      case "player_queue_move": {
        const [f, to] = [a.from as number, a.to as number];
        if (f > queuePos && to > queuePos && f < queue.length && to < queue.length) queue.splice(to, 0, ...queue.splice(f, 1));
        return queueView();
      }
      case "player_play": case "player_play_next": {
        const ids = (a.ids as string[]) ?? [];
        const key = (a.album as string | null) ?? songRows.find((s) => s.id === ids[0])?.album_key ?? "album-2";
        const al = albums.find((x) => x.key === key) ?? albums[2];
        const tr = trackList(al)[(a.start as number) ?? 0] ?? trackList(al)[0];
        const list = cmd === "player_play" ? (ids.length ? ids : trackList(al).map((x) => x.id)) : ids;
        if (cmd === "player_play") {
          queue = list.map((id) => ({ id, next: false }));
          queuePos = (a.start as number) ?? 0;
        } else {
          queue.splice(queuePos + 1, 0, ...list.map((id) => ({ id, next: true })));
          return player;
        }
        player = { id: tr.id, title: tr.title, artist: al.artist, album_key: al.key, pos_ms: 0, len_ms: tr.duration_ms, playing: true, shuffle: player?.shuffle ?? false, repeat: player?.repeat ?? "off", volume: player?.volume ?? 1, codec: "FLAC", rate: 44_100, bits: 16 };
        return player;
      }
      case "player_toggle": if (player) player = { ...player, playing: !player.playing }; return player;
      case "player_next": case "player_prev": {
        if (!player) return player;
        queuePos = Math.max(0, Math.min(queue.length - 1, queuePos + (cmd === "player_next" ? 1 : -1)));
        const s = songRows.find((x) => x.id === queue[queuePos].id)!;
        player = { ...player, id: s.id, title: s.title, artist: s.artist, album_key: s.album_key, pos_ms: 0, len_ms: s.duration_ms };
        return player;
      }
      case "player_seek": if (player) player = { ...player, pos_ms: a.ms as number }; return player;
      case "player_set_shuffle": if (player) player = { ...player, shuffle: a.on as boolean }; return player;
      case "player_set_volume": if (player) player = { ...player, volume: a.volume as number }; return player;
      case "player_set_repeat": if (player) player = { ...player, repeat: a.repeat as PlayerView["repeat"] }; return player;
      case "favorites": return [...favs];
      case "set_favorite": if (a.on) favs.add(a.id as string); else favs.delete(a.id as string); return [...favs];
      case "most_played": return songRows.filter((r) => r.artist === a.artist).slice(0, a.limit as number);
      case "os_notify": console.info("[mock] 通知", a); return null;
      case "os_notify_hide": return null;
      default:
        console.warn("[mock] 見本のない命令:", cmd, a);
        return null;
    }
  })();
  if (cmd !== "album_cover") emitPlayerSoon(cmd);
  return (await r) as T;
}
function emitPlayerSoon(cmd: string) {
  if (cmd.startsWith("player_") && player) setTimeout(() => emit("player", player), 0);
}
