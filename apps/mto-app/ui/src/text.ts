// 画面の文言（日本語と英語）。OS の言語が日本語なら日本語、それ以外は英語。
import type { DeviceKind, InfoEncoding, PresetName } from "./api";

const ja = {
  library: "ライブラリ",
  chooseLibrary: "フォルダを選ぶ",
  noLibrary: "音楽ライブラリのフォルダを選んでください",
  players: "機器",
  refresh: "更新",
  noPlayers: "機器が見つかりません。USB でつなぎ、スマホは画面ロックを解除して「ファイル転送」にしてください。",
  notRegistered: "未登録",
  register: "登録する",
  registerTitle: "機器を登録",
  edit: "設定を変える",
  name: "名前",
  kind: "機器の種類",
  preset: "形式",
  infoEncoding: "WAV の INFO タグの文字コード",
  infoEncodingHint: "タグを直して送る WAV に使います。プレーヤーが読む ID3 タグは常に UTF-8 です。",
  musicDir: "音楽を入れるフォルダ",
  topLevel: "（いちばん上）",
  songsFound: (n: number) => `${n} 曲あり`,
  otherFolder: "ほかのフォルダ",
  otherFolderHint: "例: Music/MTO、Audio",
  cancel: "やめる",
  save: "保存",
  connection: "つながり方",
  mtp: "MTP",
  drive: "USB ストレージ",
  storage: "保存領域",
  free: (free: string, total: string) => `${total} 中 ${free} 空き`,
  lastSync: "最後の同期",
  never: "まだありません",
  lastSyncValue: (at: string, copied: number, failed: number) =>
    `${at}（${copied} 曲送信${failed ? `、${failed} 曲失敗` : ""}）`,
  check: "確認する",
  sync: "同期する",
  syncing: "同期中…",
  plan: "同期の計画",
  planCopy: "送る",
  planUpdate: "送り直す",
  planSkip: "入っている",
  planConflict: "手で入れたファイルがあるので飛ばす",
  planAdopt: "記録だけ足す",
  planOrphans: "ライブラリに無くなった曲（消しません）",
  planEncode: "うち変換して送る",
  planBytes: "送る量（見積もり）",
  notEnoughSpace: "空き容量が足りません",
  nothingToDo: "送る曲はありません。",
  ffmpegMissing: "変換が必要ですが FFmpeg が見つかりません。設定で場所を指定してください。",
  encoding: (tag: string) => `変換中: ${tag}`,
  done: (copied: number, encoded: number) => `完了: ${copied} 曲送りました（うち変換 ${encoded} 曲）。`,
  failed: (n: number) => `${n} 曲を送れませんでした。`,
  settings: "設定",
  ffmpeg: "FFmpeg の場所",
  ffmpegAuto: "自動で探す",
  chooseFile: "ファイルを選ぶ",
  close: "閉じる",
  error: "エラー",
};

type Text = typeof ja;

const en: Text = {
  library: "Library",
  chooseLibrary: "Choose a folder",
  noLibrary: "Choose your music library folder",
  players: "Players",
  refresh: "Refresh",
  noPlayers: "No players found. Connect one over USB; on a phone, unlock it and choose File transfer.",
  notRegistered: "New",
  register: "Register",
  registerTitle: "Register a player",
  edit: "Change settings",
  name: "Name",
  kind: "Type of player",
  preset: "Format",
  infoEncoding: "Encoding of WAV INFO tags",
  infoEncodingHint: "Used for WAV files whose tags are rewritten. The ID3 tags players read are always UTF-8.",
  musicDir: "Music folder",
  topLevel: "(top level)",
  songsFound: (n) => `${n} songs`,
  otherFolder: "Another folder",
  otherFolderHint: "For example Music/MTO, Audio",
  cancel: "Cancel",
  save: "Save",
  connection: "Connection",
  mtp: "MTP",
  drive: "USB storage",
  storage: "Storage",
  free: (free, total) => `${free} free of ${total}`,
  lastSync: "Last sync",
  never: "Never",
  lastSyncValue: (at, copied, failed) => `${at} (${copied} sent${failed ? `, ${failed} failed` : ""})`,
  check: "Check",
  sync: "Sync",
  syncing: "Syncing…",
  plan: "Sync plan",
  planCopy: "To send",
  planUpdate: "To send again",
  planSkip: "Already there",
  planConflict: "Skipped: a file copied by hand is in the way",
  planAdopt: "Recorded only",
  planOrphans: "No longer in the library (not deleted)",
  planEncode: "Converted first",
  planBytes: "To send (estimate)",
  notEnoughSpace: "Not enough free space",
  nothingToDo: "Nothing to send.",
  ffmpegMissing: "Some songs need converting, but FFmpeg was not found. Set its location in Settings.",
  encoding: (tag) => `Converting: ${tag}`,
  done: (copied, encoded) => `Done: ${copied} songs sent (${encoded} converted).`,
  failed: (n) => `${n} songs could not be sent.`,
  settings: "Settings",
  ffmpeg: "FFmpeg location",
  ffmpegAuto: "Find automatically",
  chooseFile: "Choose a file",
  close: "Close",
  error: "Error",
};

export const isJa = navigator.language.toLowerCase().startsWith("ja");
export const t: Text = isJa ? ja : en;

export const kindLabel: Record<DeviceKind, string> = isJa
  ? { android: "Android スマホ", dap: "DAP（ハイレゾ FLAC まで）", "dap-dsd": "DAP（DSD も鳴る）", "mp3-player": "古い MP3 プレーヤー" }
  : { android: "Android phone", dap: "DAP (hi-res FLAC)", "dap-dsd": "DAP (DSD too)", "mp3-player": "Old MP3 player" };

export const infoEncodingLabel: Record<InfoEncoding, string> = isJa
  ? { utf8: "UTF-8（標準）", source: "元の曲と同じ", "shift-jis": "Shift_JIS（日本語の Windows で正しく見える）", none: "INFO は書かない" }
  : { utf8: "UTF-8 (default)", source: "Same as the original", "shift-jis": "Shift_JIS (reads right in Japanese Windows)", none: "Do not write INFO" };

export const presetLabel: Record<PresetName, string> = isJa
  ? { original: "高音質・そのまま（鳴らないものだけ変換）", flac: "FLAC にそろえる", mp3: "MP3 320kbps", opus: "容量優先（Opus 160kbps）" }
  : { original: "Original (convert only what will not play)", flac: "All FLAC", mp3: "MP3 320 kbps", opus: "Save space (Opus 160 kbps)" };
