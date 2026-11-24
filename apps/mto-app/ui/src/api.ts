// Rust 側（apps/mto-app/src/main.rs）のコマンドと、その型。
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type DeviceKind = "android" | "dap" | "dap-dsd" | "mp3-player";
export type PresetName = "original" | "flac" | "mp3" | "opus";
export type InfoEncoding = "utf8" | "source" | "shift-jis" | "none";
export type Scope = { kind: "all" } | { kind: "albums"; albums: string[] };

export interface TargetInfo {
  target: string;
  stable_id: string;
  transport: "drive" | "mtp";
  device_name: string;
  storage_name: string;
  total_bytes: number;
  free_bytes: number;
}

export interface LastSync { at: number; copied: number; failed: number }
export interface SeenInfo { transport: string; storage_name: string; total_bytes: number; free_bytes: number; mto_tracks: number; mto_bytes: number }

export interface DeviceSettings {
  name: string;
  kind: DeviceKind;
  preset: PresetName;
  music_dir: string;
  info_encoding: InfoEncoding;
  scope: Scope;
  last_sync?: LastSync | null;
  last_seen?: SeenInfo | null;
}

export interface DeviceView {
  id: string | null;
  info: TargetInfo | null;
  settings: DeviceSettings | null;
  connected: boolean;
}

export interface Settings {
  library: string | null;
  ffmpeg: string | null;
  devices: Record<string, DeviceSettings>;
  ignored: string[];
}

export interface AlbumView { key: string; title: string; artist: string; year: string | null; tracks: number; bytes: number }
export interface LibraryView { root: string; songs: number; albums: AlbumView[]; unreadable: number }
export interface MusicDirCandidate { path: string; songs: number; preferred: boolean }

export type AlbumState = "in" | "add" | "kept" | "out";
export interface DeviceStatus {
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
  album_states: Record<string, AlbumState>;
  ffmpeg_missing: string | null;
}

export interface SyncAlbumRow { key: string; title: string; artist: string; tracks: number; convert: string | null }
export type SyncEvent =
  | { kind: "started"; albums: SyncAlbumRow[]; total_tracks: number; total_bytes: number }
  | { kind: "track"; index: number; total: number; album: string; title: string; bytes: number }
  | { kind: "encoding"; tag: string }
  | { kind: "finished"; index: number; total: number; album: string; ok: boolean; error: string | null };

export interface Outcome { copied: number; adopted: number; encoded: number; replaced: number; bytes: number; failed: [string, string][]; cancelled: boolean }

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  setLibrary: (path: string) => invoke<Settings>("set_library", { path }),
  setFfmpeg: (path: string | null) => invoke<Settings>("set_ffmpeg", { path }),
  loadLibrary: (force: boolean) => invoke<LibraryView>("load_library", { force }),
  albumCover: (key: string) => invoke<string | null>("album_cover", { key }),
  listDevices: () => invoke<DeviceView[]>("list_devices"),
  musicDirs: (target: string) => invoke<MusicDirCandidate[]>("music_dirs", { target }),
  registerDevice: (target: string, settings: DeviceSettings) => invoke<string>("register_device", { target, settings }),
  updateDevice: (id: string, settings: DeviceSettings) => invoke<Settings>("update_device", { id, settings }),
  ignoreDevice: (stableId: string) => invoke<Settings>("ignore_device", { stableId }),
  setAlbumIncluded: (id: string, key: string, include: boolean) => invoke<Settings>("set_album_included", { id, key, include }),
  setScope: (id: string, scope: Scope) => invoke<Settings>("set_scope", { id, scope }),
  deviceStatus: (target: string, id: string, total: number, free: number) =>
    invoke<DeviceStatus>("device_status", { target, id, total, free }),
  estimatePresets: (kind: DeviceKind) => invoke<Record<PresetName, number>>("estimate_presets", { kind }),
  startSync: (target: string, id: string) => invoke<Outcome>("start_sync", { target, id }),
  cancelSync: () => invoke<void>("cancel_sync"),
  onSync: (f: (e: SyncEvent) => void): Promise<UnlistenFn> => listen<SyncEvent>("sync", (e) => f(e.payload)),
};

/** バイト数を、数と単位に分けて返す（数は大きく、単位は小さく出すため）。 */
export function bytesParts(b: number): [string, string] {
  if (b >= 1e9) return [(b / 1e9).toFixed(b >= 1e11 ? 0 : 1), "GB"];
  if (b >= 1e6) return [(b / 1e6).toFixed(0), "MB"];
  return [Math.max(0, Math.round(b / 1e3)).toString(), "KB"];
}

export function bytesText(b: number): string {
  const [n, u] = bytesParts(b);
  return `${n} ${u}`;
}
