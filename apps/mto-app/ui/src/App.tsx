// 画面の骨組み。上のバー（ロゴ・検索・再読み込みと設定）、左にサイドバー（LIBRARY と DEVICES）、
// 中央にアルバム、右に選んだ機器のパネル。パネルは機器を選んでいるときだけ出す。
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type DeviceStatus, type DeviceView, type LibraryView, type Settings } from "./api";
import { Field, HoloDefs, Icon, IconButton } from "./ui";
import { Library } from "./Library";
import { DevicePanel } from "./DevicePanel";
import { SyncPanel, syncPct, type SyncState } from "./SyncView";
import { RegisterDialog } from "./RegisterDialog";
import { SettingsDialog } from "./SettingsDialog";
import { kindIcon, kindLabel, t } from "./text";

const deviceKey = (d: DeviceView) => d.id ?? d.info?.target ?? "";
const deviceName = (d: DeviceView) => d.settings?.name ?? d.info?.device_name ?? "";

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
  const autoSelected = useRef(false);
  const statusSeq = useRef(0);

  const current = devices?.find((d) => deviceKey(d) === selected) ?? null;
  const syncing = sync !== null && !sync.outcome && !sync.error;

  // ---- 読み込み ----
  const refreshDevices = useCallback(async () => {
    try {
      const ds = await api.listDevices();
      setDevices(ds);
      // 最初の一度だけ、つながっている登録済みの機器を選んでおく。
      const first = autoSelected.current ? undefined : ds.find((d) => d.connected && d.settings);
      if (first) autoSelected.current = true;
      setSelected((cur) => (cur && ds.some((d) => deviceKey(d) === cur) ? cur : first ? deviceKey(first) : null));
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

  // 選んだ機器の様子（容量の内訳、アルバムごとの状態、次回の同期）。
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
    setSync({ deviceKey: deviceKey(current), deviceName: deviceName(current), albums: [], totalTracks: 0, totalBytes: 0, index: 0, finished: 0, bytesDone: 0, doneByAlbum: {}, currentAlbum: null, currentTitle: null, encoding: null, outcome: null, error: null, endedAt: null });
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
      setSync((s) => (s ? { ...s, outcome, endedAt: Date.now() / 1000 } : s));
    } catch (err) {
      setSync((s) => (s ? { ...s, error: String(err), endedAt: Date.now() / 1000 } : s));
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

  const syncHere = sync && current && sync.deviceKey === deviceKey(current);
  const panelOpen = !!current;

  return (
    <div className="app">
      <HoloDefs />
      <header className="topbar">
        <span className="logo">{t.appName}</span>
        <div className="mid">
          <Field bare className="search" icon="search" value={query} placeholder={t.search} label={t.searchLabel} type="search" onChange={setQuery} />
        </div>
        <div className="end">
          <IconButton icon="refresh" label={t.reload} disabled={syncing || !settings?.library} onClick={() => void loadLibrary(true)} />
          <IconButton icon="settings" label={t.settings} onClick={() => setShowSettings(true)} />
        </div>
      </header>

      <div className={panelOpen ? "body with-panel" : "body"}>
        {panelOpen && (
          <div className={current.connected ? "c-dir" : "c-dir off"} aria-hidden="true">
            <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
              <path d="M5.5 12H18.5M13 6.5L18.5 12L13 17.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
            </svg>
          </div>
        )}

        <nav className="side">
          <div className="grp">
            <span className="t-cap">LIBRARY</span>
            <button type="button" className="nav-a" aria-current="page">
              <Icon name="album" />
              {t.albums}
            </button>
          </div>
          <div className="grp">
            <span className="t-cap">DEVICES</span>
            {devices?.length === 0 && (
              <div className="v16" style={{ padding: "8px 24px", gap: 4 }}>
                <span className="t-body dim">{t.noDevices}</span>
                <span className="t-sub mute">{t.noDevicesSub}</span>
              </div>
            )}
            {(devices ?? []).map((d) => {
              const key = deviceKey(d);
              const isSyncing = syncing && sync?.deviceKey === key;
              const kind = d.settings ? kindLabel[d.settings.kind][0] : t.notSetUp;
              const sub = isSyncing ? t.syncingPct(syncPct(sync!)) : !d.settings ? t.notSetUp : null;
              const label = d.connected ? kind : `${kind} · ${t.notConnected}`;
              return (
                <button
                  key={key}
                  type="button"
                  className="nav-a dev"
                  aria-current={key === selected ? "page" : undefined}
                  onClick={() => !syncing && setSelected((cur) => (cur === key ? null : key))}
                >
                  <span role="img" aria-label={label} title={label} style={{ color: d.connected ? "var(--silver-hi)" : "#5e626a" }}>
                    <Icon name={isSyncing ? "progress_activity" : d.settings ? kindIcon[d.settings.kind] : "devices"} className={isSyncing ? "spin" : undefined} />
                  </span>
                  <span style={{ display: "flex", flexDirection: "column", gap: 2, paddingTop: 1, minWidth: 0 }}>
                    <span className="ellipsis" style={{ color: d.connected ? "var(--text)" : "var(--text-3)" }}>{deviceName(d)}</span>
                    {sub && <span className="mute" style={{ fontSize: 12 }}>{sub}</span>}
                  </span>
                </button>
              );
            })}
          </div>
        </nav>

        <Library
          library={library}
          libState={libState}
          libError={libError}
          query={query}
          device={current}
          status={status}
          sync={syncHere ? sync : null}
          hasLibraryFolder={!!settings?.library}
          libraryPath={settings?.library ?? null}
          onChooseLibrary={chooseLibrary}
          onReload={() => void loadLibrary(true)}
          onToggle={toggleAlbum}
        />

        {panelOpen &&
          (syncHere ? (
            <SyncPanel sync={sync} device={current} onCancel={() => void api.cancelSync()} onClose={closeSync} />
          ) : (
            <DevicePanel
              device={current}
              status={status}
              statusError={statusError}
              busy={syncing}
              onSync={startSync}
              onEdit={() => setRegistering({ device: current, mode: current.settings ? "edit" : "new" })}
              onSettings={() => setShowSettings(true)}
            />
          ))}
      </div>

      {registering && (
        <RegisterDialog
          device={registering.device}
          mode={registering.mode}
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
        <SettingsDialog settings={settings} onChange={setSettings} onChooseLibrary={chooseLibrary} onClose={() => setShowSettings(false)} />
      )}
    </div>
  );
}
