// Rust 側（apps/mto-app/src/main.rs）のコマンドと、その型。
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type DeviceKind = "android" | "dap" | "dap-dsd" | "mp3-player";
export type PresetName = "original" | "flac" | "mp3" | "opus";
export type InfoEncoding = "utf8" | "source" | "shift-jis" | "none";

export interface TargetInfo {
  target: string;
  transport: "drive" | "mtp";
  device_name: string;
  storage_name: string;
  total_bytes: number;
  free_bytes: number;
}

export interface LastSync {
  at: number;
  copied: number;
  failed: number;
}

export interface DeviceSettings {
  name: string;
  kind: DeviceKind;
  preset: PresetName;
  music_dir: string;
  info_encoding: InfoEncoding;
  last_sync?: LastSync | null;
}

export interface DeviceView {
  info: TargetInfo;
  id: string | null;
  settings: DeviceSettings | null;
}

export interface Settings {
  library: string | null;
  ffmpeg: string | null;
  devices: Record<string, DeviceSettings>;
}

export interface MusicDirCandidate {
  path: string;
  songs: number;
  preferred: boolean;
}

export interface PlanView {
  library_songs: number;
  copy: number;
  update: number;
  adopt: number;
  skip: number;
  conflict: number;
  orphans: number;
  to_encode: number;
  bytes: number;
  free_bytes: number | null;
  conflicts: string[];
  encodes: [string, string][];
  ffmpeg_missing: string | null;
}

export type ProgressEvent =
  | { kind: "start"; index: number; total: number; dest: string; bytes: number }
  | { kind: "encoding"; index: number; total: number; tag: string }
  | { kind: "done"; index: number; total: number }
  | { kind: "failed"; index: number; total: number; error: string };

export interface OutcomeView {
  copied: number;
  adopted: number;
  encoded: number;
  replaced: number;
  bytes: number;
  failed: [string, string][];
}

export const api = {
  listDevices: () => invoke<DeviceView[]>("list_devices"),
  getSettings: () => invoke<Settings>("get_settings"),
  setLibrary: (path: string) => invoke<Settings>("set_library", { path }),
  setFfmpeg: (path: string | null) => invoke<Settings>("set_ffmpeg", { path }),
  musicDirs: (target: string) => invoke<MusicDirCandidate[]>("music_dirs", { target }),
  registerDevice: (target: string, settings: DeviceSettings) =>
    invoke<string>("register_device", { target, settings }),
  planSync: (target: string, id: string) => invoke<PlanView>("plan_sync", { target, id }),
  startSync: (target: string, id: string) => invoke<OutcomeView>("start_sync", { target, id }),
  onProgress: (f: (e: ProgressEvent) => void): Promise<UnlistenFn> =>
    listen<ProgressEvent>("sync-progress", (e) => f(e.payload)),
};

export function formatBytes(b: number): string {
  if (b >= 1e9) return `${(b / 1e9).toFixed(1)} GB`;
  if (b >= 1e6) return `${(b / 1e6).toFixed(1)} MB`;
  return `${Math.round(b / 1e3)} KB`;
}
