// 中央：アルバムの一覧。機器を選んでいるときは、その機器との同期状態をジャケット右下の印で見せる。
import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type AlbumState, type AlbumView, type DeviceStatus, type DeviceView, type LibraryView } from "./api";
import { bytesText, count } from "./format";
import type { SyncState } from "./SyncView";
import { Button, Icon, Seg } from "./ui";
import { t } from "./text";

type Filter = "all" | "synced" | "adding" | "out";

export function Library(props: {
  library: LibraryView | null;
  libState: "idle" | "loading" | "error";
  libError: string | null;
  query: string;
  device: DeviceView | null;
  status: DeviceStatus | null;
  sync: SyncState | null;
  hasLibraryFolder: boolean;
  libraryPath: string | null;
  onChooseLibrary: (path: string) => void;
  onReload: () => void;
  onToggle: (key: string, include: boolean) => void;
}) {
  const { library, device, status, sync } = props;
  const [filter, setFilter] = useState<Filter>("all");
  const [covers, setCovers] = useState<Record<string, string | null>>({});

  // ジャケットを少しずつ読む（同時に 3 つまで）。
  useEffect(() => {
    if (!library) return;
    let stop = false;
    const queue = library.albums.map((a) => a.key).filter((k) => !(k in covers));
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

  const registered = !!device?.settings;
  useEffect(() => {
    if (!registered) setFilter("all");
  }, [registered]);

  const stateOf = (a: AlbumView): AlbumState | null => {
    if (!device?.settings) return null;
    if (status) return status.album_states[a.key] ?? "out";
    const scope = device.settings.scope;
    return scope.kind === "all" || scope.albums.includes(a.key) ? "add" : "out";
  };

  const albums = useMemo(() => {
    const q = props.query.trim().toLowerCase();
    return (library?.albums ?? []).filter((a) => {
      if (q && !`${a.title} ${a.artist}`.toLowerCase().includes(q)) return false;
      const s = stateOf(a);
      if (filter === "synced") return s === "in" || s === "kept";
      if (filter === "adding") return s === "add";
      if (filter === "out") return s === "out";
      return true;
    });
  }, [library, props.query, filter, status, device]); // eslint-disable-line react-hooks/exhaustive-deps

  const chooseFolder = async () => {
    const dir = await open({ directory: true, multiple: false });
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
        {registered && (
          <Seg<Filter>
            value={filter}
            label={t.filterLabel(name)}
            onChange={setFilter}
            options={[
              ["all", t.filterAll],
              ["synced", t.filterSynced],
              ["adding", t.filterAdding],
              ["out", t.filterNotSynced],
            ]}
          />
        )}
      </div>

      {!library && <span className="t-sub">{props.libState === "error" ? props.libError : t.readingLibrary}</span>}
      {library && props.libState === "loading" && <span className="t-sub">{t.readingLibrary}</span>}

      <div className="albums">
        {albums.map((a) => {
          const s = stateOf(a);
          const included = s === "in" || s === "add";
          const busy = busyAlbum === a.key;
          const done = sync?.doneByAlbum[a.key] ?? 0;
          const cover = covers[a.key] ? (
            <img className={s === "out" ? "cover out" : "cover"} src={covers[a.key]!} alt="" draggable={false} />
          ) : (
            <div className={s === "out" ? "cover empty out" : "cover empty"}>{covers[a.key] === null ? a.title : ""}</div>
          );
          const badgeLabel = s === "in" || s === "kept" ? t.badgeSynced : s === "add" ? t.badgeAdding : t.badgeAdd;
          const badgeTitle = s === "in" || s === "kept" ? t.filterSynced : s === "add" ? t.filterAdding : t.badgeAdd;
          return (
            <div key={a.key} className="album">
              <div className="art">
                {cover}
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
                  <span
                    role="progressbar"
                    aria-label={`${t.transferring} ${Math.round((done / a.tracks) * 100)}%`}
                    style={{ position: "absolute", left: 0, right: 0, bottom: 0, height: 4, background: "rgba(11,11,13,0.6)" }}
                  >
                    <span className="mto-holo" style={{ display: "block", height: "100%", width: `${Math.min(100, (done / a.tracks) * 100)}%` }} />
                  </span>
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
