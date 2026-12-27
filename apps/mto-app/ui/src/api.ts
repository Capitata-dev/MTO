// Rust 側（apps/mto-app/src/main.rs）のコマンドと、その型。
import { invoke, listen, type UnlistenFn } from "./host";
import type { SyncState } from "./SyncView";

export type DeviceKind = "android" | "dap" | "dap-dsd" | "mp3-player";
export type PresetName = "original" | "flac" | "mp3" | "opus";
export type InfoEncoding = "utf8" | "source" | "shift-jis" | "none";
export type OnConnect = "nothing" | "show" | "auto";
export type FolderLayout = "artist-album" | "album" | "flat" | "same-as-library";
export type Scope = { kind: "all" } | { kind: "albums"; albums: string[] };

export interface TargetInfo {
  target: string;
  stable_id: string;
  transport: "drive" | "mtp" | "aoa";
  device_name: string;
  storage_name: string;
  total_bytes: number;
  free_bytes: number;
}

export interface LastSync { at: number; copied: number; failed: number }
export interface SeenInfo { transport: string; storage_name: string; total_bytes: number; free_bytes: number; mto_tracks: number; mto_bytes: number; at: number; synced_albums: string[] }

export interface DeviceSettings {
  name: string;
  kind: DeviceKind;
  preset: PresetName;
  music_dir: string;
  info_encoding: InfoEncoding;
  layout?: FolderLayout;
  scope: Scope;
  /** 機器に入れるプレイリスト（自動更新プレイリストなど）の ID。 */
  playlists?: string[];
  /** アルバムとは別に1曲ずつ入れた曲（曲の id）。 */
  songs?: string[];
  on_connect: OnConnect;
  last_sync?: LastSync | null;
  last_seen?: SeenInfo | null;
  /** この機器に入れる音楽の上限（バイト）。なければ上限なし。 */
  max_bytes?: number | null;
}

/** ライブラリの読み込みの進み具合。 */
export interface ScanProgress { done: number; total: number; albums: number }
/** 増えた曲（フォルダーごと）。pending は調べる前、ok はもともと情報がそろっていたもの。 */
export interface NewAlbum { folder: string; path?: string; title: string; artist: string | null; songs: number; status: "pending" | "ok" | "added" | "review"; album_key: string }
/** discs: 曲名の分からない盤で、まだ調べていないものがある。applied: この調べで曲名を当てはめた。 */
export interface NewSongs { root: string; albums: NewAlbum[]; songs: number; discs: boolean; applied: boolean }
export interface CandidateTrack { disc: number; number: number; title: string; artist: string; length_ms: number | null }
/** CDDB サーバーの候補か。Disc ID が 8 桁で別の CD と重なることがあるので、曲名を確かめてもらう。 */
export const isCddb = (releaseId: string) => releaseId.startsWith("cddb:");
export interface AlbumCandidate { release_id: string; title: string; artist: string; date: string | null; country: string | null; track_count: number; tracks: CandidateTrack[] }
export interface ReviewFile { id: string; file: string; duration_ms: number }
/** folder: 当てはめたときにアルバムが入るフォルダー。 */
export interface MatchCandidate extends AlbumCandidate { folder: string }
export interface AlbumMatch { files: ReviewFile[]; candidates: MatchCandidate[]; lookup_error: string | null }
/** lookup_error: MusicBrainz に問い合わせられなかった（曲の一覧は出せる）。 */
export interface Review { folder: string; files: ReviewFile[]; candidates: AlbumCandidate[]; lookup_error: string | null }
/** 充電のためだけにつないだスマホ。stable_id は「表示しない」に使う。 */
/** MTO Link とつなぐ様子（none: まだ / connecting: つないでいる / setup: USB の準備がまだ / failed: つなげなかった）。 */
/** MTO Link とペアにするときに出すもの。 */
export interface PairView { serial: string; name: string; code: string; wrong: number }
export type LinkState = "none" | "connecting" | "setup" | "failed";
export interface ChargingPhone { stable_id: string; name: string; serial: string; link: LinkState; error: string | null }

export interface DeviceView {
  id: string | null;
  info: TargetInfo | null;
  settings: DeviceSettings | null;
  connected: boolean;
}

export interface Settings {
  library: string | null;
  /** 追加したライブラリのフォルダー。 */
  library_extra?: string[];
  ffmpeg: string | null;
  devices: Record<string, DeviceSettings>;
  ignored: string[];
  ignored_names?: Record<string, string>;
  cd: CdSettings;
  notify: NotifySettings;
  cache: CacheSettings;
  scan?: ScanSettings;
  playback?: PlaybackSettings;
  background?: BackgroundSettings;
}

/** ウィンドウを閉じたら通知領域に残す・Windows の起動時に開く。 */
export interface BackgroundSettings { close_to_tray: boolean; start_at_login: boolean; tray_hint_shown?: boolean }

/** アプリの裏側からの知らせ（`bg`）。機器の見張りと同期は裏側が受け持ち、画面はそれを映す。 */
export type BgEvent =
  | { kind: "devices"; devices: DeviceView[] }
  | { kind: "show"; key: string; preview: boolean }
  | { kind: "new-device"; device: DeviceView }
  | { kind: "toast"; tag: string; action: string }
  | { kind: "sync"; sync: SyncState | null; queue: string[] };
/** pending：ウィンドウがないあいだに起きたこと。 */
export interface BgState { sync: SyncState | null; queue: string[]; pending: BgEvent[] }

/** ライブラリの読み込み：起動時に読み直す・増えた曲を調べる。 */
export interface ScanSettings { on_start: boolean; lookup_new: boolean }

export type RipFormat = "flac" | "wav";
export interface CdSettings { dir: string | null; format: RipFormat; lookup: boolean; covers: boolean; reimport?: boolean; cddb_url?: string | null }
export interface NotifySettings { connect: boolean; sync_done: boolean }
export interface CacheSettings { enabled: boolean; max_gb: number }

export interface AlbumView { key: string; title: string; artist: string; year: string | null; tracks: number; bytes: number; added: number | null; genre: string | null; duration_ms: number }
export interface TrackView { id: string; no: number | null; disc: number | null; title: string; artist: string | null; duration_ms: number; format: string }
export interface AlbumDetail { formats: string[]; location: string; tracks: TrackView[] }
export interface TrackPlan { state: "in" | "add" | "conflict"; convert: string | null }
export interface FfmpegInfo { path: string; version: string; is_gpl: boolean }
export interface LibraryView { root: string; songs: number; albums: AlbumView[]; unreadable: number }
export interface MusicDirCandidate { path: string; songs: number; preferred: boolean }

export type AlbumState = "in" | "add" | "kept" | "out";
/** 機器にあって PC にないアルバム（取り込める）。 */
export interface DeviceOnlyAlbum {
  /** 機器の中のフォルダー（取り込むときに渡す）。 */
  key: string;
  title: string;
  artist: string;
  songs: number;
  bytes: number;
  /** 形式（例：FLAC、MP3 320 kbps）。 */
  format: string;
  /** MTO が変換して入れた曲（元の音質ではない）。 */
  converted: boolean;
  /** 機器の曲から取り出したジャケット（data URL）。 */
  cover?: string | null;
}

export interface DeviceStatus {
  /** 同期すると「音楽の上限」を何バイト超えるか（超えなければ 0）。 */
  limit_over?: number;
  total_bytes: number;
  free_bytes: number;
  mto_bytes: number;
  mto_tracks: number;
  other_bytes: number;
  next_tracks: number;
  next_bytes: number;
  to_encode: number;
  conflicts: string[];
  orphans: number;
  /** 次の同期で消す曲（同期の対象から外した曲）。 */
  remove_tracks?: number;
  /** 次の同期で書き直す・消すプレイリストのファイル（曲を送るときは 0）。 */
  playlists_pending?: number;
  remove_bytes?: number;
  removing?: { title: string; artist: string; album_key: string }[];
  /** 次の同期で送るアルバム。 */
  adding?: { album_key: string; songs: number; convert: string | null }[];
  album_states: Record<string, AlbumState>;
  ffmpeg_missing: string | null;
}

export interface SyncAlbumRow { key: string; title: string; artist: string; tracks: number; convert: string | null }
export type SyncWait = { state: "waiting"; left_ms: number } | { state: "skipped" };
export type SyncEvent =
  | { kind: "waiting"; wait: SyncWait }
  | { kind: "started"; albums: SyncAlbumRow[]; total_tracks: number; total_bytes: number }
  | { kind: "track"; index: number; total: number; album: string; title: string; bytes: number }
  | { kind: "encoding"; tag: string }
  | { kind: "bytes"; done: number }
  | { kind: "finished"; index: number; total: number; album: string; ok: boolean; error: string | null };

export interface FailedView { album: string; title: string; reason: "encode" | "read" | "other"; detail: string }
export interface Outcome { copied: number; adopted: number; encoded: number; replaced: number; bytes: number; failed: FailedView[]; cancelled: boolean; cancelled_on_phone?: boolean; skipped?: boolean; disconnected: boolean; free_bytes: number | null }

export interface PropsFile { path: string; format: string; channels: number | null; bitrate_kbps: number | null; duration_ms: number; size: number; modified: number | null }
export interface PropsView { values: Record<string, string>; mixed: string[]; count: number; editable: boolean; file: PropsFile | null; album_key: string | null }
export interface CdDriveView { drive: string; name: string }
export interface CdReleaseView {
  release_id: string;
  title: string;
  artist: string;
  date: string | null;
  country: string | null;
  exact: boolean;
  disc_number: number;
  disc_total: number;
  tracks: { number: number; title: string; artist: string }[];
  folder: string;
  existing: number[];
}
export type DiscView =
  | { state: "no-disc" }
  | { state: "no-audio" }
  | {
      state: "ready";
      drive: string;
      product: string | null;
      disc_id: string;
      tracks: { number: number; seconds: number }[];
      total_seconds: number;
      releases: CdReleaseView[];
      unknown_folder: string;
      unknown_existing: number[];
      lookup_error: string | null;
    };
export type RipEvent =
  | { kind: "track"; number: number }
  | { kind: "progress"; number: number; ratio: number }
  | { kind: "done"; number: number; existed: boolean };
export interface RipOutcome { done: number[]; cancelled: boolean; unreadable: { track: number; seconds: number } | null }

export type Mood = "calm" | "bright" | "energetic" | "wistful" | "focus" | "sleep";
export type Tempo = "any" | "slow" | "medium" | "fast";
export type Vocals = "any" | "vocal" | "instrumental";
export type AutoRule =
  | { kind: "mood"; moods: Mood[]; tempo: Tempo; vocals: Vocals }
  | { kind: "random" }
  | { kind: "recent" }
  | { kind: "forgotten"; days: number }
  | { kind: "sync-added"; device: string; at: number }
  | { kind: "played" }
  | { kind: "most-played" }
  | { kind: "artist"; name: string };
export type Refresh = "on-connect" | "daily" | "manual";
export interface PlaylistSummary {
  id: string;
  name: string;
  rule: AutoRule | null;
  size: number | null;
  refresh: Refresh | null;
  exclude_previous: boolean | null;
  tracks: number;
  duration_ms: number;
  album_keys: string[];
  created: number;
  updated: number;
}
export interface SongRow { id: string; title: string; artist: string; album: string; album_key: string; no: number | null; disc: number | null; duration_ms: number; year: string | null; genre: string | null; composer: string | null; added: number | null; format: string }
export interface SongPage { total: number; duration_ms: number; songs: SongRow[] }
export interface PreviewView { tracks: number; duration_ms: number; songs: SongRow[] }
export interface AutoSettings { name: string; rule: AutoRule; size: number; refresh: Refresh; excludePrevious: boolean }

export const api = {
  setLanguage: (english: boolean) => invoke<void>("set_language", { english }),
  playlists: () => invoke<PlaylistSummary[]>("playlists_list"),
  librarySongs: () => invoke<SongPage>("library_songs"),
  playlistTracks: (id: string) => invoke<SongRow[]>("playlist_tracks", { id }),
  playlistCreate: (name: string, ids: string[]) => invoke<PlaylistSummary>("playlist_create", { name, ids }),
  playlistAdd: (id: string, ids: string[]) => invoke<PlaylistSummary>("playlist_add", { id, ids }),
  playlistSetTracks: (id: string, ids: string[]) => invoke<PlaylistSummary>("playlist_set_tracks", { id, ids }),
  playlistRename: (id: string, name: string) => invoke<PlaylistSummary>("playlist_rename", { id, name }),
  playlistDelete: (id: string) => invoke<void>("playlist_delete", { id }),
  playlistCreateAuto: (s: AutoSettings) => invoke<PlaylistSummary>("playlist_create_auto", { ...s }),
  playlistUpdateAuto: (id: string, s: AutoSettings) => invoke<PlaylistSummary>("playlist_update_auto", { id, ...s }),
  playlistRefresh: (id: string) => invoke<PlaylistSummary>("playlist_refresh", { id }),
  playlistPreview: (rule: AutoRule, size: number) => invoke<PreviewView>("playlist_preview", { rule, size }),
  getSettings: () => invoke<Settings>("get_settings"),
  setLibrary: (path: string) => invoke<Settings>("set_library", { path }),
  setFfmpeg: (path: string | null) => invoke<Settings>("set_ffmpeg", { path }),
  setCdSettings: (cd: CdSettings) => invoke<Settings>("set_cd_settings", { cd }),
  setNotify: (notify: NotifySettings) => invoke<Settings>("set_notify", { notify }),
  setBackground: (background: BackgroundSettings) => invoke<Settings>("set_background", { background }),
  bgState: () => invoke<BgState>("bg_state"),
  bgSync: (key: string, skipEncode: boolean, resume: boolean, now: boolean) => invoke<void>("bg_sync", { key, skipEncode, resume, now }),
  bgCloseSync: () => invoke<void>("bg_close_sync"),
  bgUnqueue: (key: string) => invoke<void>("bg_unqueue", { key }),
  bgUiBusy: (busy: boolean) => invoke<void>("bg_ui_busy", { busy }),
  onBg: (f: (e: BgEvent) => void): Promise<UnlistenFn> => listen<BgEvent>("bg", (e) => f(e.payload)),
  setCache: (cache: CacheSettings) => invoke<Settings>("set_cache", { cache }),
  cacheSize: () => invoke<number>("cache_size"),
  cacheClear: () => invoke<number>("cache_clear"),
  openDoc: (which: "license" | "third-party" | "privacy" | "cddb" | "github" | "ffmpeg" | "capitata") => invoke<void>("open_doc", { which }),
  loadLibrary: (force: boolean) => invoke<LibraryView>("load_library", { force }),
  albumCover: (key: string) => invoke<string | null>("album_cover", { key }),
  listDevices: () => invoke<DeviceView[]>("list_devices"),
  musicDirs: (target: string) => invoke<MusicDirCandidate[]>("music_dirs", { target }),
  registerDevice: (target: string, settings: DeviceSettings) => invoke<string>("register_device", { target, settings }),
  updateDevice: (id: string, settings: DeviceSettings) => invoke<Settings>("update_device", { id, settings }),
  ignoreDevice: (stableId: string, name?: string) => invoke<Settings>("ignore_device", { stableId, name }),
  setAlbumIncluded: (id: string, key: string, include: boolean) => invoke<Settings>("set_album_included", { id, key, include }),
  setScope: (id: string, scope: Scope) => invoke<Settings>("set_scope", { id, scope }),
  setDevicePlaylists: (id: string, playlists: string[]) => invoke<Settings>("set_device_playlists", { id, playlists }),
  setSongIncluded: (id: string, song: string, include: boolean) => invoke<Settings>("set_song_included", { id, song, include }),
  deviceStatus: (target: string, id: string, total: number, free: number) =>
    invoke<DeviceStatus>("device_status", { target, id, total, free }),
  estimatePresets: (kind: DeviceKind) => invoke<Record<PresetName, number>>("estimate_presets", { kind }),
  startSync: (target: string, id: string, skipEncode = false, now = false) => invoke<Outcome>("start_sync", { target, id, skipEncode, now }),
  /** 同期の前の待ちで、PC の「今すぐ同期」（true）と「今回は同期しない」（false）。 */
  aoaDecide: (go: boolean) => invoke<void>("aoa_decide", { go }),
  /** MTO Link が入ったスマホとして覚える。now なら今すぐつなぎ、そうでなければケーブルを挿し直したときにつなぐ。 */
  aoaRemember: (serial: string, now: boolean) => invoke<void>("aoa_remember", { serial, now }),
  /** MTP でつないだ Android を、MTO Link を入れるスマホとして覚える（ケーブルを挿し直したらつなぐ）。retro なら MTP のままでも切り替える。 */
  aoaRememberMtp: (target: string, retro: boolean) => invoke<void>("aoa_remember_mtp", { target, retro }),
  /** USB の準備（管理者の確認が出る）。 */
  aoaSetup: () => invoke<void>("aoa_setup"),
  /** スマホで「今回は同期しない」のあとに「今すぐ同期」が押された（送り先）。 */
  /** MTO Link とペアにする：数字を出す（違う数字が入力されたときも来る）。 */
  onAoaPair: (f: (p: PairView) => void): Promise<UnlistenFn> => listen<PairView>("aoa-pair", (e) => f(e.payload)),
  /** ペアにし終えた（またはやめた）。 */
  onAoaPairEnd: (f: (serial: string) => void): Promise<UnlistenFn> => listen<string>("aoa-pair-end", (e) => f(e.payload)),
  aoaPairCancel: (serial: string) => invoke<void>("aoa_pair_cancel", { serial }),
  /** MTO Link とのつながりが変わった。 */
  onAoaState: (f: () => void): Promise<UnlistenFn> => listen("aoa-state", () => f()),
  albumDetail: (key: string) => invoke<AlbumDetail>("album_detail", { key }),
  albumPlan: (key: string, target: string, id: string) => invoke<Record<string, TrackPlan>>("album_plan", { key, target, id }),
  ffmpegInfo: () => invoke<FfmpegInfo>("ffmpeg_info"),
  unignoreDevice: (stableId: string) => invoke<Settings>("unignore_device", { stableId }),
  appVersion: () => invoke<string>("app_version"),
  cancelSync: () => invoke<void>("cancel_sync"),
  onSync: (f: (e: SyncEvent) => void): Promise<UnlistenFn> => listen<SyncEvent>("sync", (e) => f(e.payload)),
  /** 自動更新プレイリストを選び直した（機器を接続したとき）。 */
  onPlaylistsChanged: (f: () => void): Promise<UnlistenFn> => listen("playlists-changed", () => f()),
  cdDrives: () => invoke<CdDriveView[]>("cd_drives"),
  cdInfo: (drive: string) => invoke<DiscView>("cd_info", { drive }),
  cdCover: (releaseId: string) => invoke<string | null>("cd_cover", { releaseId }),
  cdRip: (drive: string, releaseId: string | null, tracks: number[], again = false) => invoke<RipOutcome>("cd_rip", { drive, releaseId, tracks, again }),
  cdSearch: (drive: string, query: string) => invoke<string[]>("cd_search", { drive, query }),
  cdCancel: () => invoke<void>("cd_cancel"),
  removeDevice: (id: string) => invoke<Settings>("remove_device", { id }),
  /** 機器にあって PC にないアルバム（MTO が入れて PC から消えたものと、手で入れたもの）。 */
  deviceOnlyAlbums: (target: string, id: string) => invoke<DeviceOnlyAlbum[]>("device_only_albums", { target, id }),
  /** 機器のアルバムを PC のライブラリに取り込み、この機器の同期の対象に入れる（機器の曲はそのまま使う）。 */
  importFromDevice: (target: string, id: string, keys: string[]) => invoke<Settings>("import_from_device", { target, id, keys }),
  propsRead: (album: string | null, ids: string[]) => invoke<PropsView>("props_read", { album, ids }),
  propsSave: (album: string | null, ids: string[], changes: Record<string, string>) => invoke<void>("props_save", { album, ids, changes }),
  reveal: (album: string | null, ids: string[]) => invoke<void>("reveal", { album, ids }),
  /** ファイルをごみ箱に移す。移した曲の数を返す。 */
  deleteSongs: (albums: string[], ids: string[]) => invoke<number>("delete_songs", { albums, ids }),
  /** エクスプローラーから落とした曲・フォルダーをライブラリにコピーする。 */
  /** USB ストレージを取り外す（Windows の「安全な取り外し」と同じ）。 */
  ejectDevice: (key: string) => invoke<void>("eject_device", { key }),
  importDropped: (paths: string[]) => invoke<{ added: number; already: number }>("import_dropped", { paths }),
  cdTray: (drive: string) => invoke<boolean | null>("cd_tray", { drive }),
  cdToggleTray: (drive: string) => invoke<boolean>("cd_toggle_tray", { drive }),
  onRip: (f: (e: RipEvent) => void): Promise<UnlistenFn> => listen<RipEvent>("rip", (e) => f(e.payload)),
  // 再生。album を渡せばアルバムの曲順、ids なら渡した順。start は何曲目から。
  playerPlay: (album: string | null, ids: string[], start = 0) => invoke<PlayerView>("player_play", { album, ids, start }),
  playerPlayNext: (album: string | null, ids: string[]) => invoke<PlayerView>("player_play_next", { album, ids }),
  playerToggle: () => invoke<PlayerView | null>("player_toggle"),
  playerNext: () => invoke<PlayerView | null>("player_next"),
  playerPrev: () => invoke<PlayerView | null>("player_prev"),
  playerSeek: (ms: number) => invoke<PlayerView | null>("player_seek", { ms }),
  playerSetShuffle: (on: boolean) => invoke<PlayerView | null>("player_set_shuffle", { on }),
  playerSetRepeat: (repeat: Repeat) => invoke<PlayerView | null>("player_set_repeat", { repeat }),
  playerSetVolume: (volume: number) => invoke<PlayerView>("player_set_volume", { volume }),
  playerQueue: () => invoke<QueueView>("player_queue"),
  favorites: () => invoke<string[]>("favorites"),
  setScan: (scan: ScanSettings) => invoke<Settings>("set_scan", { scan }),
  setPlayback: (playback: PlaybackSettings) => invoke<Settings>("set_playback", { playback }),
  setLibraryExtra: (paths: string[]) => invoke<Settings>("set_library_extra", { paths }),
  newSongs: () => invoke<NewSongs>("new_songs"),
  lookupNewSongs: () => invoke<NewSongs>("lookup_new_songs"),
  reviewCandidates: (folder: string, query: string | null) => invoke<Review>("review_candidates", { folder, query }),
  candidateCover: (releaseId: string) => invoke<string | null>("candidate_cover", { releaseId }),
  applyCandidate: (folder: string, releaseId: string) => invoke<NewSongs>("apply_candidate", { folder, releaseId }),
  dismissNewSongs: () => invoke<void>("dismiss_new_songs"),
  setAlbumImage: (key: string, path: string) => invoke<void>("set_album_image", { key, path }),
  albumMatch: (key: string, query: string | null) => invoke<AlbumMatch>("album_match", { key, query }),
  albumApply: (key: string, releaseId: string) => invoke<void>("album_apply", { key, releaseId }),
  /** 貼り付けた曲名の見本（アルバムの曲と、当てはめたときのフォルダー）。 */
  albumPastePlan: (key: string, title: string, artist: string, titles: string[]) => invoke<{ files: ReviewFile[]; folder: string }>("album_paste_plan", { key, title, artist, titles }),
  albumPasteApply: (key: string, title: string, artist: string, titles: string[]) => invoke<void>("album_paste_apply", { key, title, artist, titles }),
  setFavorite: (id: string, on: boolean, name: string) => invoke<string[]>("set_favorite", { id, on, name }),
  mostPlayed: (artist: string, limit: number) => invoke<SongRow[]>("most_played", { artist, limit }),
  playerQueueRemove: (index: number) => invoke<QueueView>("player_queue_remove", { index }),
  playerQueueMove: (from: number, to: number) => invoke<QueueView>("player_queue_move", { from, to }),
  playerQueueJump: (index: number) => invoke<PlayerView | null>("player_queue_jump", { index }),
  playerAutoplayJump: (index: number) => invoke<PlayerView | null>("player_autoplay_jump", { index }),
  playerState: () => invoke<PlayerView | null>("player_state"),
  /** 前回の続き（列・曲・位置・音量）を一時停止のまま戻す。 */
  playerRestore: () => invoke<PlayerView | null>("player_restore"),
  onLibraryScan: (f: (p: ScanProgress) => void): Promise<UnlistenFn> => listen<ScanProgress>("library-scan", (e) => f(e.payload)),
  chargingPhones: () => invoke<ChargingPhone[]>("charging_phones"),
  /** Windows の通知。アプリが前に出ているときは出さない（osNotify を使う）。 */
  osNotifyRaw: (tag: string, title: string, body: string, buttons: { id: string; label: string }[]) => invoke<void>("os_notify", { tag, title, body, buttons }),
  osNotifyHide: (tag: string) => invoke<void>("os_notify_hide", { tag }),
  onPlayer: (f: (v: PlayerView) => void): Promise<UnlistenFn> => listen<PlayerView>("player", (e) => f(e.payload)),
};

export type Repeat = "off" | "all" | "one";

/** 再生の今の状態（再生中は 0.25 秒ごとに "player" で届く）。 */
export interface PlaybackSettings {
  /** 出力の周波数（Hz）。null ならオフ。 */
  upsample: number | null;
  best_quality: boolean;
  exclusive: boolean;
}

export type PlayerView = {
  id: string | null;
  title: string;
  artist: string;
  album_key: string | null;
  pos_ms: number;
  len_ms: number;
  playing: boolean;
  shuffle: boolean;
  repeat: Repeat;
  /** 音量（0〜1）。 */
  volume: number;
  /** 曲の形式（FLAC など）・元の周波数・ビット数。 */
  codec: string | null;
  rate: number | null;
  bits: number | null;
  /** 出力の周波数と、排他モードか。 */
  out_rate?: number;
  exclusive?: boolean;
};

export interface QueueItem { id: string; title: string; artist: string; album_key: string; len_ms: number; next: boolean; /** 自動再生で入った曲か。 */ auto?: boolean }
/** 再生待ちの列（再生する順）と、今の曲が何番目か。 */
export interface QueueView { items: QueueItem[]; current: number | null; autoplay?: QueueItem[] }

/** アプリが前に出ていないときだけ、Windows の通知を出す。 */
export function osNotify(tag: string, title: string, body = "", buttons: { id: string; label: string }[] = []): void {
  if (document.hasFocus()) return;
  void api.osNotifyRaw(tag, title, body, buttons).catch(console.error);
}
