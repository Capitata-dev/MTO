// Tauri の中で動いているときは本物を、ブラウザー（localhost の開発サーバー）で開いたときは
// 見本のデータ（mock.ts）を使う。画面のコードは Tauri を直接読まず、ここを通す。
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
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

/** エクスプローラーからのドロップ。over は重ねているあいだ、drop は落としたとき（パス付き）、leave は外れたとき。
 *  ブラウザーでは、落としたファイルの名前から見本のパスを作る。 */
export type FileDrop = { type: "over" } | { type: "drop"; paths: string[] } | { type: "leave" };
export function onFileDrop(f: (e: FileDrop) => void): Promise<UnlistenFn> {
  if (inTauri) {
    return getCurrentWebview().onDragDropEvent((ev) => {
      const p = ev.payload;
      if (p.type === "enter" || p.type === "over") f({ type: "over" });
      else if (p.type === "drop") f({ type: "drop", paths: p.paths });
      else f({ type: "leave" });
    });
  }
  const files = (e: DragEvent) => !!e.dataTransfer && [...e.dataTransfer.types].includes("Files");
  const over = (e: DragEvent) => {
    if (!files(e)) return;
    e.preventDefault();
    f({ type: "over" });
  };
  const leave = (e: DragEvent) => {
    if (files(e) && !e.relatedTarget) f({ type: "leave" });
  };
  const drop = (e: DragEvent) => {
    if (!files(e)) return;
    e.preventDefault();
    f({ type: "drop", paths: [...(e.dataTransfer?.files ?? [])].map((x) => `C:\\Users\\me\\Music\\${x.name}`) });
  };
  window.addEventListener("dragover", over);
  window.addEventListener("dragleave", leave);
  window.addEventListener("drop", drop);
  return Promise.resolve(() => {
    window.removeEventListener("dragover", over);
    window.removeEventListener("dragleave", leave);
    window.removeEventListener("drop", drop);
  });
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
