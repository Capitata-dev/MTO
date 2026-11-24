// 中央: ライブラリのグリッド。選んだ機器に入っているかを、ジャケットの角の印（形）で見せる。
import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type AlbumState, type AlbumView, type DeviceStatus, type DeviceView, type LibraryView } from "./api";
import { IconCheck, IconMinus, IconPlus } from "./icons";
import { t } from "./text";

type Filter = "all" | "in" | "out";

export function Library(props: {
  library: LibraryView | null;
  libState: "idle" | "loading" | "error";
  libError: string | null;
  query: string;
  device: DeviceView | null;
  status: DeviceStatus | null;
  hasLibraryFolder: boolean;
  onChooseLibrary: (path: string) => void;
  onToggle: (key: string, include: boolean) => void;
}) {
  const { library, device, status } = props;
  const [filter, setFilter] = useState<Filter>("all");
  const [covers, setCovers] = useState<Record<string, string | null>>({});

  // ジャケットを少しずつ読む（同時に3つまで）。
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
      if (filter === "in") return s === "in" || s === "kept";
      if (filter === "out") return s === "out" || s === "add";
      return true;
    });
  }, [library, props.query, filter, status, device]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!props.hasLibraryFolder) {
    return (
      <main className="main" style={{ alignItems: "flex-start" }}>
        <span className="label">LIBRARY</span>
        <span style={{ fontSize: 24, fontWeight: 400 }}>{t.noLibrary}</span>
        <button
          className="btn-primary"
          style={{ padding: "0 32px" }}
          onClick={async () => {
            const dir = await open({ directory: true, multiple: false });
            if (typeof dir === "string") props.onChooseLibrary(dir);
          }}
        >
          {t.chooseFolder}
        </button>
      </main>
    );
  }

  const name = device?.settings?.name ?? "";
  return (
    <main className="main">
      <div style={{ display: "flex", alignItems: "flex-end", justifyContent: "space-between", gap: "16px 24px", flexWrap: "wrap" }}>
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <span className="label">LIBRARY</span>
          {library ? (
            <span style={{ display: "flex", alignItems: "baseline", gap: 20 }}>
              <span>
                <span className="n" style={{ fontSize: "clamp(40px, 4.2vw, 56px)", fontWeight: 200, lineHeight: 1 }}>{library.songs}</span>
                <span style={{ fontSize: 16, color: "var(--text-2)" }}>{t.songs}</span>
              </span>
              <span>
                <span className="n" style={{ fontSize: "clamp(40px, 4.2vw, 56px)", fontWeight: 200, lineHeight: 1 }}>{library.albums.length}</span>
                <span style={{ fontSize: 16, color: "var(--text-2)" }}>{t.discs}</span>
              </span>
            </span>
          ) : (
            <span className="sub">{props.libState === "error" ? props.libError : t.loadingLibrary}</span>
          )}
        </div>
        {device?.settings && (
          <div role="group" style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <button className="chip" aria-pressed={filter === "all"} onClick={() => setFilter("all")}>{t.all}</button>
            <button className="chip" aria-pressed={filter === "in"} onClick={() => setFilter("in")}>{t.onDevice(name)}</button>
            <button className="chip" aria-pressed={filter === "out"} onClick={() => setFilter("out")}>{t.notOnDevice}</button>
          </div>
        )}
      </div>

      {props.libState === "loading" && library && <span className="sub">{t.loadingLibrary}</span>}
      {device?.settings && library && library.albums.length > 0 && <span className="sub" style={{ marginTop: -12 }}>{t.toggleHint(name)}</span>}

      <div className="grid">
        {albums.map((a) => {
          const s = stateOf(a);
          const included = s === "in" || s === "add";
          const label = s === "in" ? t.stateIn : s === "add" ? t.stateAdd : s === "kept" ? t.stateKept : t.stateOut;
          const cover = covers[a.key] ? (
            <img className="cover" src={covers[a.key]!} alt="" draggable={false} />
          ) : (
            <div className="cover cover-empty">{covers[a.key] === null ? a.title : ""}</div>
          );
          return (
            <div key={a.key} style={{ display: "flex", flexDirection: "column", gap: 12, minWidth: 0 }}>
              {s === null ? (
                <div style={{ position: "relative" }}>{cover}</div>
              ) : (
                <button
                  className="album-btn"
                  data-out={!included && s !== "kept"}
                  aria-pressed={included}
                  aria-label={`${a.title}: ${label}。${included ? t.exclude : t.include}`}
                  onClick={() => props.onToggle(a.key, !included)}
                >
                  {cover}
                  <span className="album-hover">{included ? t.exclude : t.include}</span>
                  <span className="badge">
                    {s === "in" || s === "kept" ? <IconCheck /> : s === "add" ? <IconPlus /> : <IconMinus color="#8A8E96" />}
                  </span>
                </button>
              )}
              <div style={{ display: "flex", flexDirection: "column", gap: 4, minWidth: 0 }}>
                <span style={{ fontSize: 13, fontWeight: 400, lineHeight: 1.5, overflowWrap: "anywhere" }}>{a.title}</span>
                <span className="sub" style={{ overflowWrap: "anywhere" }}>
                  {a.artist} · <span className="n">{a.tracks}</span>{t.songs}
                </span>
                {s !== null && <span className="album-state" data-on={included || s === "kept"}>{label}</span>}
              </div>
            </div>
          );
        })}
      </div>
    </main>
  );
}
