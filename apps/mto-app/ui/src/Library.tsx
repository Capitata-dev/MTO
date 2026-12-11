// ライブラリのフォルダーをまだ選んでいないとき・見つからないとき・読み込みを始める前の画面。
// アルバムの一覧はホーム（Home.tsx）と「すべて見る」（ListView）が受け持つ。
import { useEffect, useRef, useState } from "react";
import { openDialog } from "./host";
import { api, type AlbumState, type AlbumView, type DeviceStatus, type DeviceView, type LibraryView } from "./api";
import { Button, Icon } from "./ui";
import { t } from "./text";

export type Sort = "artist" | "album" | "added" | "year";

/** 機器ごとのアルバムの状態。つながっていれば機器を調べた結果、つながっていなければ最後に見たときの記録と同期の対象から。 */
export function albumState(key: string, device: DeviceView | null, status: DeviceStatus | null): AlbumState | null {
  const s = device?.settings;
  if (!s) return null;
  if (status && device?.connected) return status.album_states[key] ?? "out";
  const inScope = s.scope.kind === "all" || s.scope.albums.includes(key);
  const synced = s.last_seen?.synced_albums?.includes(key) ?? false;
  if (inScope) return synced ? "in" : "add";
  return synced ? "kept" : "out";
}

/** ジャケットを少しずつ読む（同時に 3 つまで）。読んだものは覚えておく。 */
/** ジャケットを差し替えたときに知らせる（detail はアルバムの鍵）。 */
export const coverChanged = new EventTarget();

export function useCovers(library: LibraryView | null): Record<string, string | null> {
  const [covers, setCovers] = useState<Record<string, string | null>>({});
  // 読んだときのアルバムの中身（曲数と大きさ）。中身が変わったアルバムは読み直す
  // （CD の取り込み中は、ジャケットの入った曲がまだないことがある）。
  const seen = useRef<Record<string, string>>({});
  useEffect(() => {
    const on = (e: Event) => {
      const key = (e as CustomEvent<string>).detail;
      void api.albumCover(key).then((url) => setCovers((c) => ({ ...c, [key]: url })), console.error);
    };
    coverChanged.addEventListener("change", on);
    return () => coverChanged.removeEventListener("change", on);
  }, []);
  useEffect(() => {
    if (!library) return;
    let stop = false;
    const sig = (a: AlbumView) => `${a.tracks}:${a.bytes}`;
    const queue = library.albums.filter((a) => !(a.key in covers) || seen.current[a.key] !== sig(a)).map((a) => a.key);
    for (const a of library.albums) seen.current[a.key] = sig(a);
    const worker = async () => {
      while (!stop && queue.length) {
        const key = queue.shift()!;
        const url = await api.albumCover(key).catch(() => null);
        if (!stop) setCovers((c) => ({ ...c, [key]: url }));
      }
    };
    void Promise.all([worker(), worker(), worker()]);
    return () => {
      stop = true;
    };
  }, [library]); // eslint-disable-line react-hooks/exhaustive-deps
  return covers;
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

export function sortAlbums(list: AlbumView[], sort: Sort): AlbumView[] {
  const by = (a: AlbumView, b: AlbumView) => collator.compare(a.artist, b.artist) || collator.compare(a.title, b.title);
  const out = [...list];
  if (sort === "artist") out.sort(by);
  if (sort === "album") out.sort((a, b) => collator.compare(a.title, b.title) || by(a, b));
  if (sort === "added") out.sort((a, b) => (b.added ?? 0) - (a.added ?? 0) || by(a, b));
  if (sort === "year") out.sort((a, b) => (b.year ?? "").localeCompare(a.year ?? "") || by(a, b));
  return out;
}

export function Cover({ url, title, out, size }: { url: string | null | undefined; title: string; out?: boolean; size?: number }) {
  const style = size ? { width: size, height: size } : undefined;
  return url ? (
    <img className={out ? "cover out" : "cover"} src={url} alt="" draggable={false} style={style} />
  ) : (
    <div className={out ? "cover empty out" : "cover empty"} style={style}>{url === null ? title : ""}</div>
  );
}

export function Library(props: {
  libState: "idle" | "loading" | "error";
  hasLibraryFolder: boolean;
  libraryPath: string | null;
  onChooseLibrary: (path: string) => void;
  onReload: () => void;
}) {
  const chooseFolder = async () => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir === "string") props.onChooseLibrary(dir);
  };

  if (!props.hasLibraryFolder || props.libState === "error") {
    const missing = props.hasLibraryFolder;
    return (
      <main className="main" style={{ position: "relative" }}>
        <div className="c-state c-center">
          <Icon name={missing ? "folder_off" : "library_music"} size={40} className={missing ? "err" : undefined} />
          <h1 className="t-head">{missing ? t.folderNotFound : t.chooseLibrary}</h1>
          {missing && <p className="t-sub">{t.folderNotFoundSub(props.libraryPath ?? "")}</p>}
          <div className="h8" style={{ marginTop: 8 }}>
            {missing && <Button onClick={props.onReload}>{t.reloadShort}</Button>}
            <Button kind={missing ? undefined : "primary"} onClick={chooseFolder}>{missing ? t.changeFolder : t.chooseFolder}</Button>
          </div>
        </div>
      </main>
    );
  }

  return (
    <main className="main">
      <span className="t-sub">{t.readingLibrary}</span>
    </main>
  );
}
