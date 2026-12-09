// Tauri の中で動いているときは本物を、ブラウザー（localhost の開発サーバー）で開いたときは
// 見本のデータ（mock.ts）を使う。画面のコードは Tauri を直接読まず、ここを通す。
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { open as tauriOpen, type OpenDialogOptions } from "@tauri-apps/plugin-dialog";

export type { UnlistenFn };
export { LogicalSize };

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) return tauriInvoke<T>(cmd, args);
  return import("./mock").then((m) => m.mockInvoke<T>(cmd, args ?? {}));
}

export function listen<T>(event: string, f: (e: { payload: T }) => void): Promise<UnlistenFn> {
  if (inTauri) return tauriListen<T>(event, f);
  return import("./mock").then((m) => m.mockListen<T>(event, f));
}

export async function openDialog(options: OpenDialogOptions): Promise<string | null> {
  if (inTauri) {
    const r = await tauriOpen(options);
    return typeof r === "string" ? r : null;
  }
  return options.directory ? "D:\\Music" : "C:\\ffmpeg\\bin\\ffmpeg.exe";
}

/** ブラウザーでは何もしない窓。最小化などのボタンが押されても壊れないようにする。 */
interface WindowLike {
  isMaximized(): Promise<boolean>;
  onResized(f: () => void): Promise<UnlistenFn>;
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  close(): Promise<void>;
  innerSize(): Promise<{ width: number; height: number }>;
  scaleFactor(): Promise<number>;
  setMinSize(s: LogicalSize): Promise<void>;
  setSize(s: LogicalSize): Promise<void>;
}

const browserWindow: WindowLike = {
  isMaximized: async () => false,
  onResized: async (f) => {
    window.addEventListener("resize", f);
    return () => window.removeEventListener("resize", f);
  },
  minimize: async () => undefined,
  toggleMaximize: async () => undefined,
  close: async () => undefined,
  innerSize: async () => ({ width: window.innerWidth, height: window.innerHeight }),
  scaleFactor: async () => 1,
  setMinSize: async () => undefined,
  setSize: async () => undefined,
};

export function currentWindow(): WindowLike {
  return inTauri ? (getCurrentWindow() as unknown as WindowLike) : browserWindow;
}
