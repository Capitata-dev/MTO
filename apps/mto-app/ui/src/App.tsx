// 画面の骨組み。上に名前の帯、左に機器、中央にライブラリ（同期中は進み具合）、右に選んだ機器。
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type DeviceStatus, type DeviceView, type LibraryView, type Settings } from "./api";
import { ConnDot, HoloDefs, IconGear, IconRefresh, IconSearch } from "./icons";
import { Library } from "./Library";
import { DevicePanel } from "./DevicePanel";
import { SyncMain, SyncPanel, type SyncState } from "./SyncView";
import { RegisterDialog } from "./RegisterDialog";
import { SettingsDialog } from "./SettingsDialog";
import { t, whenText } from "./text";

export const deviceKey = (d: DeviceView) => d.id ?? d.info?.target ?? "";
export const deviceName = (d: DeviceView) => d.settings?.name ?? d.info?.device_name ?? "";

export function App() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [devices, setDevices] = useState<DeviceView[] | null>(null);
  const [library, setLibrary] = useState<LibraryView | null>(null);
  const [libState, setLibState] = useState<"idle" | "loading" | "error">("idle");
  const [libError, setLibError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [status, setStatus] = useState<DeviceStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [sync, setSync] = useState<SyncState | null>(null);
  const [registering, setRegistering] = useState<{ device: DeviceView; mode: "new" | "edit" } | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  const prompted = useRef(new Set<string>());
  const statusSeq = useRef(0);

  const current = devices?.find((d) => deviceKey(d) === selected) ?? null;
  const syncing = sync !== null && !sync.outcome && !sync.error;

  // ---- 読み込み ----
  const refreshDevices = useCallback(async () => {
    try {
      const ds = await api.listDevices();
      setDevices(ds);
      setSelected((cur) => (cur && ds.some((d) => deviceKey(d) === cur) ? cur : ds[0] ? deviceKey(ds[0]) : null));
      // 登録していない機器が新しくつながったら、一度だけ登録の画面を出す。
      const fresh = ds.find((d) => d.connected && !d.settings && d.info && !prompted.current.has(d.info.stable_id));
      if (fresh?.info) {
        prompted.current.add(fresh.info.stable_id);
        setRegistering((r) => r ?? { device: fresh, mode: "new" });
      }
    } catch (e) {
      console.error(e);
      setDevices((d) => d ?? []);
    }
  }, []);

  const loadLibrary = useCallback(async (force: boolean) => {
    setLibState("loading");
    setLibError(null);
    try {
      setLibrary(await api.loadLibrary(force));
      setLibState("idle");
    } catch (e) {
      setLibError(String(e));
      setLibState("error");
    }
  }, []);

  useEffect(() => {
    api.getSettings().then((s) => {
      setSettings(s);
      if (s.library) void loadLibrary(false);
    });
    void refreshDevices();
  }, [loadLibrary, refreshDevices]);

  // つないだり外したりに気づくため、同期中でなければ数秒ごとに機器を見直す。
  useEffect(() => {
    if (syncing) return;
    const h = window.setInterval(() => void refreshDevices(), 5000);
    return () => window.clearInterval(h);
  }, [syncing, refreshDevices]);

  // 選んだ機器の様子（容量の内訳、アルバムごとの状態、次の同期）。
  const refreshStatus = useCallback(async () => {
    const seq = ++statusSeq.current;
    setStatusError(null);
    if (!current?.connected || !current.id || !current.settings || !current.info || !library) {
      setStatus(null);
      return;
    }
    try {
      const s = await api.deviceStatus(current.info.target, current.id, current.info.total_bytes, current.info.free_bytes);
      if (seq === statusSeq.current) setStatus(s);
    } catch (e) {
      if (seq === statusSeq.current) {
        setStatus(null);
        setStatusError(String(e));
      }
    }
  }, [current?.connected, current?.id, current?.info?.target, current?.settings, library]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!syncing) void refreshStatus();
  }, [refreshStatus, syncing]);

  // ---- 操作 ----
  const chooseLibrary = async (path: string) => {
    setSettings(await api.setLibrary(path));
    await loadLibrary(true);
  };

  const toggleAlbum = async (key: string, include: boolean) => {
    if (!current?.id) return;
    const s = await api.setAlbumIncluded(current.id, key, include);
    setSettings(s);
    setDevices((ds) => ds?.map((d) => (d.id === current.id ? { ...d, settings: s.devices[current.id!] ?? d.settings } : d)) ?? ds);
  };

  const startSync = async () => {
    if (!current?.id || !current.info) return;
    const target = current.info.target;
    const id = current.id;
    setSync({ deviceName: deviceName(current), albums: [], totalTracks: 0, totalBytes: 0, index: 0, finished: 0, bytesDone: 0, doneByAlbum: {}, currentAlbum: null, currentTitle: null, encoding: null, outcome: null, error: null });
    const un = await api.onSync((e) => {
      setSync((s) => {
        if (!s) return s;
        switch (e.kind) {
          case "started":
            return { ...s, albums: e.albums, totalTracks: e.total_tracks, totalBytes: e.total_bytes };
          case "track":
            return { ...s, index: e.index, currentAlbum: e.album, currentTitle: e.title, encoding: null, pendingBytes: e.bytes };
          case "encoding":
            return { ...s, encoding: e.tag };
          case "finished":
            return {
              ...s,
              finished: s.finished + 1,
              bytesDone: s.bytesDone + (e.ok ? (s.pendingBytes ?? 0) : 0),
              doneByAlbum: { ...s.doneByAlbum, [e.album]: (s.doneByAlbum[e.album] ?? 0) + 1 },
            };
        }
      });
    });
    try {
      const outcome = await api.startSync(target, id);
      setSync((s) => (s ? { ...s, outcome } : s));
    } catch (err) {
      setSync((s) => (s ? { ...s, error: String(err) } : s));
    } finally {
      un();
      setSettings(await api.getSettings());
    }
  };

  const closeSync = () => {
    setSync(null);
    void refreshDevices();
    void refreshStatus();
  };

  const sortedDevices = useMemo(() => devices ?? [], [devices]);

  return (
    <div className="app">
      <HoloDefs />
      <header className="topbar">
        <span className="wordmark" style={{ paddingLeft: 28 }}>MUSIC TAKE-OUT</span>
        <div style={{ display: "flex", alignItems: "center", minWidth: 0, padding: "0 clamp(12px, 2.4vw, 32px)" }}>
          <label className="topbar-search">
            <IconSearch />
            <input
              type="search"
              aria-label={t.search}
              placeholder={t.search}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              style={{ flex: 1, minWidth: 0, background: "transparent", border: 0, outline: "none", fontSize: 13 }}
            />
          </label>
        </div>
        <div style={{ display: "flex", justifyContent: "flex-end", gap: 4, paddingRight: 16 }}>
          <button className="btn-tool" title={t.rescan} onClick={() => void loadLibrary(true)} disabled={syncing || !settings?.library}>
            <IconRefresh />
            {t.rescanShort}
          </button>
          <button className="btn-tool" onClick={() => setShowSettings(true)}>
            <IconGear />
            {t.settings}
          </button>
        </div>
      </header>

      <div className="body">
        <nav className="side" aria-label="DEVICES">
          <span className="label side-title">DEVICES</span>
          {devices === null && <span className="sub" style={{ padding: "0 28px" }}>…</span>}
          {devices?.length === 0 && <span className="sub" style={{ padding: "14px 28px", lineHeight: 1.7 }}>{t.noPlayers}</span>}
          {sortedDevices.map((d) => {
            const key = deviceKey(d);
            const isSyncing = syncing && current && deviceKey(current) === key;
            const state = isSyncing ? "syncing" : d.connected ? "on" : "off";
            const sub = isSyncing
              ? t.syncingShort
              : !d.settings
                ? `${t.connected} · ${t.notRegistered}`
                : d.connected
                  ? `${t.connected} · ${d.info?.storage_name ?? ""}`
                  : `${t.disconnected} · ${d.settings.last_sync ? t.lastSyncedAgo(whenText(d.settings.last_sync.at)) : t.neverSynced}`;
            return (
              <button key={key} className="device-row" aria-current={key === selected} onClick={() => !syncing && setSelected(key)}>
                <span style={{ width: 20, display: "grid", placeItems: "center", paddingTop: 6 }}>
                  <ConnDot state={state} label={d.connected ? t.connected : t.disconnected} />
                </span>
                <span style={{ display: "flex", flexDirection: "column", gap: 4, minWidth: 0 }}>
                  <span style={{ fontSize: 15, fontWeight: 400 }}>{deviceName(d)}</span>
                  <span className={d.connected ? "sub" : "sub weak"}>{sub}</span>
                </span>
              </button>
            );
          })}
          <div className="side-spacer" style={{ flex: 1 }} />
          <div className="side-foot">
            <span className="sub">{t.libraryFolder}</span>
            <span style={{ fontSize: 12, wordBreak: "break-all" }}>{settings?.library ?? t.noLibrary}</span>
          </div>
        </nav>

        {sync ? (
          <SyncMain sync={sync} />
        ) : (
          <Library
            library={library}
            libState={libState}
            libError={libError}
            query={query}
            device={current}
            status={status}
            onChooseLibrary={chooseLibrary}
            onToggle={toggleAlbum}
            hasLibraryFolder={!!settings?.library}
          />
        )}

        {sync ? (
          <SyncPanel sync={sync} onCancel={() => void api.cancelSync()} onClose={closeSync} />
        ) : (
          <DevicePanel
            device={current}
            status={status}
            statusError={statusError}
            library={library}
            onSync={startSync}
            onEdit={() => current && setRegistering({ device: current, mode: current.settings ? "edit" : "new" })}
          />
        )}
      </div>

      {registering && (
        <RegisterDialog
          device={registering.device}
          mode={registering.mode}
          librarySongs={library?.songs ?? 0}
          onClose={() => setRegistering(null)}
          onIgnore={async (stableId) => {
            setSettings(await api.ignoreDevice(stableId));
            setRegistering(null);
            await refreshDevices();
          }}
          onSaved={async (id) => {
            setRegistering(null);
            setSettings(await api.getSettings());
            await refreshDevices();
            if (id) setSelected(id);
          }}
        />
      )}
      {showSettings && settings && (
        <SettingsDialog
          settings={settings}
          onChange={setSettings}
          onChooseLibrary={chooseLibrary}
          onClose={() => setShowSettings(false)}
        />
      )}
    </div>
  );
}
