// 中央：アルバムの一覧。機器を選んでいるときは、その機器との同期状態をジャケット右下の印で見せる。
// ジャケットを押すとアルバムの詳細を開く。印を押すと同期の対象に入れたり外したりする。
import { useEffect, useMemo, useRef, useState } from "react";
import { tiltPress, useReorder } from "./motion";
import { openDialog } from "./host";
import { api, type AlbumState, type AlbumView, type DeviceStatus, type DeviceView, type LibraryView } from "./api";
import { bytesText, count } from "./format";
import { albumRatio, GlideBar, type SyncState } from "./SyncView";
import { Button, Icon, Seg, Select } from "./ui";
import { t } from "./text";

export type Filter = "all" | "synced" | "adding" | "out";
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
  library: LibraryView | null;
  libState: "idle" | "loading" | "error";
  libError: string | null;
  query: string;
  device: DeviceView | null;
  status: DeviceStatus | null;
  sync: SyncState | null;
  covers: Record<string, string | null>;
  filter: Filter;
  sort: Sort;
  hasLibraryFolder: boolean;
  libraryPath: string | null;
  onFilter: (f: Filter) => void;
  onSort: (s: Sort) => void;
  onOpen: (key: string) => void;
  /** 右クリック（メニューキー）とAlt+Enter（プロパティ）。 */
  onAlbumMenu: (e: React.MouseEvent, key: string) => void;
  onAlbumProps: (key: string) => void;
  onChooseLibrary: (path: string) => void;
  onReload: () => void;
  onToggle: (key: string, include: boolean) => void;
}) {
  const { library, device, status, sync, covers, filter } = props;
  const registered = !!device?.settings;
  const stateOf = (a: AlbumView) => albumState(a.key, device, status);

  const grid = useRef<HTMLDivElement>(null);
  const albums = useMemo(() => {
    const q = props.query.trim().toLowerCase();
    const list = (library?.albums ?? []).filter((a) => {
      if (q && !`${a.title} ${a.artist}`.toLowerCase().includes(q)) return false;
      if (!registered) return true;
      const s = stateOf(a);
      if (filter === "synced") return s === "in" || s === "kept";
      if (filter === "adding") return s === "add";
      if (filter === "out") return s === "out";
      return true;
    });
    return sortAlbums(list, props.sort);
  }, [library, props.query, filter, props.sort, status, device]); // eslint-disable-line react-hooks/exhaustive-deps
  // 絞り込みと並べ替えで、ジャケットが新しい場所へすべる。
  useReorder(grid, `${props.filter}|${props.sort}`);

  const chooseFolder = async () => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir === "string") props.onChooseLibrary(dir);
  };

  if (!props.hasLibraryFolder || (props.libState === "error" && !library)) {
    const missing = props.hasLibraryFolder;
    return (
      <main className="main" style={{ position: "relative" }}>
        <div className="c-state c-center">
          <Icon name={missing ? "folder_off" : "library_music"} size={40} className={missing ? "err" : undefined} />
          <h1 className="t-head">{missing ? t.folderNotFound : t.chooseLibrary}</h1>
          <p className="t-sub">{missing ? t.folderNotFoundSub(props.libraryPath ?? "") : t.chooseLibrarySub}</p>
          <div className="h8" style={{ marginTop: 8 }}>
            {missing && <Button onClick={props.onReload}>{t.reloadShort}</Button>}
            <Button kind={missing ? undefined : "primary"} onClick={chooseFolder}>{missing ? t.changeFolder : t.chooseFolder}</Button>
          </div>
        </div>
      </main>
    );
  }

  const totalBytes = library?.albums.reduce((n, a) => n + a.bytes, 0) ?? 0;
  const name = device?.settings?.name ?? "";
  const busyAlbum = sync && !sync.outcome && !sync.error ? sync.currentAlbum : null;

  return (
    <main className="main">
      <div className="h8" style={{ justifyContent: "space-between", gap: 16, flexWrap: "wrap" }}>
        <div className="h8" style={{ alignItems: "baseline", gap: 12 }}>
          <h1 className="t-title">{t.albums}</h1>
          {library && <span className="t-sub tnum">{t.librarySummary(count(library.albums.length), count(library.songs), bytesText(totalBytes))}</span>}
        </div>
        <div className="h8">
          {registered && (
            <span title={t.filterCompared(name)}>
              <Seg<Filter>
                value={filter}
                label={t.filterLabel(name)}
                onChange={props.onFilter}
                options={[
                  ["all", t.filterAll],
                  ["synced", t.filterSynced],
                  ["adding", t.filterAdding],
                  ["out", t.filterNotSynced],
                ]}
              />
            </span>
          )}
          <Select<Sort>
            width="w1"
            value={props.sort}
            label={t.sortLabel}
            onChange={props.onSort}
            options={[
              ["artist", t.sortArtist],
              ["album", t.sortAlbum],
              ["added", t.sortAdded],
              ["year", t.sortYear],
            ]}
          />
        </div>
      </div>

      {!library && <span className="t-sub">{props.libState === "error" ? props.libError : t.readingLibrary}</span>}
      {library && props.libState === "loading" && <span className="t-sub">{t.readingLibrary}</span>}

      <div className="albums" ref={grid}>
        {albums.map((a) => {
          const s = stateOf(a);
          const included = s === "in" || s === "add";
          const busy = busyAlbum === a.key;
          const ratio = sync && busy ? albumRatio(sync, a.key, a.tracks) : 0;
          const badgeLabel = s === "in" || s === "kept" ? t.badgeSynced : s === "add" ? t.badgeAdding : t.badgeAdd;
          const badgeTitle = s === "in" || s === "kept" ? t.filterSynced : s === "add" ? t.filterAdding : t.badgeAdd;
          return (
            <div key={a.key} className="album" data-key={a.key}>
              <div className="art">
                <button
                  type="button"
                  className="cover-btn"
                  aria-label={t.albumDetails(a.title)}
                  onClick={() => props.onOpen(a.key)}
                  onPointerDown={(e) => tiltPress(e.currentTarget, e)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    props.onAlbumMenu(e, a.key);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && e.altKey) {
                      e.preventDefault();
                      props.onAlbumProps(a.key);
                    }
                  }}
                >
                  <Cover url={covers[a.key]} title={a.title} out={s === "out"} />
                </button>
                {s !== null && !busy && (
                  <button
                    type="button"
                    className={s === "out" ? "badge add-hover" : "badge"}
                    aria-pressed={included || s === "kept"}
                    aria-label={`${a.title}：${badgeLabel}`}
                    title={badgeTitle}
                    disabled={!!busyAlbum}
                    onClick={() => props.onToggle(a.key, !included)}
                  >
                    <Icon name={s === "in" || s === "kept" ? "check" : "add"} size={18} />
                  </button>
                )}
                {busy && (
                  <GlideBar ratio={ratio} className="cover-prog" role="progressbar" aria-label={`${t.transferring} ${Math.floor(ratio * 100)}%`} />
                )}
              </div>
              <div style={{ display: "flex", flexDirection: "column", minWidth: 0 }}>
                <span className="ellipsis" title={a.title}>{a.title}</span>
                <span className="t-sub ellipsis" title={a.artist}>{a.artist}</span>
              </div>
            </div>
          );
        })}
      </div>
    </main>
  );
}
