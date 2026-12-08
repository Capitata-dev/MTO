// 画面の骨組み。上のバー（ロゴ・検索・再読み込みと設定）、左にサイドバー（LIBRARY と DEVICES）、
// 中央にアルバム、右に選んだ機器のパネル。パネルは機器を選んでいるときだけ出す。
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { albumArrive, albumBack, albumOpen, pageEnter, pageLeave } from "./motion";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { api, type CdDriveView, type DeviceStatus, type DeviceView, type LibraryView, type PlayerView, type PlaylistSummary, type Settings, type SongRow } from "./api";
import { Playlists } from "./Playlists";
import { AutoPlaylistDialog } from "./AutoPlaylistDialog";
import { SearchSongs } from "./SearchSongs";
import { Tour, tourDone } from "./Tour";
import { DeletePlaylistPop, PlaylistDetail, PlaylistEditDialog, PlaylistNameDialog } from "./PlaylistDetail";
import { Player, usePlayer } from "./Player";
import { ConfirmPop, Field, HoloDefs, Icon, IconButton } from "./ui";
import { Library, albumState, sortAlbums, useCovers, type Filter, type Sort } from "./Library";
import { ContextMenu, menuPoint, type MenuItem, type MenuState } from "./Menu";
import { PropsDialog } from "./PropsDialog";
import { AlbumDetail } from "./AlbumDetail";
import { SettingsPage } from "./SettingsPage";
import { when } from "./format";
import { DevicePanel } from "./DevicePanel";
import { SyncPanel, syncPct, type SyncState } from "./SyncView";
import { RegisterDialog } from "./RegisterDialog";
import { WindowButtons } from "./WindowButtons";
import { Pops, type Pop } from "./Pops";
import { CdImport } from "./CdImport";
import { bytesText } from "./format";
import { kindIcon, kindLabel, t } from "./text";

/** ウィンドウの最低の大きさ（tauri.conf.json の minWidth / minHeight と同じ）と、機器パネルを開いているときの最低幅。 */
const MIN_WIDTH = 1200;
const MIN_WIDTH_PANEL = 1320;
const MIN_HEIGHT = 600;

type View = { kind: "albums" } | { kind: "album"; key: string } | { kind: "settings" } | { kind: "cd" } | { kind: "playlists" } | { kind: "playlist"; id: string };
const pageKey = (v: View) => (v.kind === "album" ? `album:${v.key}` : v.kind === "playlist" ? `playlist:${v.id}` : v.kind);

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
  const [view, setViewRaw] = useState<View>({ kind: "albums" });
  // 画面を移るときの動き：一覧とアルバムの間はコンティニュアム、ほかはターンスタイル（motion.ts）。
  const viewRef = useRef(view);
  viewRef.current = view;
  const moving = useRef<"turn" | "open" | "back" | null>(null);
  const setView = (v: View) => {
    const cur = viewRef.current;
    if (pageKey(cur) !== pageKey(v)) {
      if (v.kind === "album" && cur.kind === "albums") {
        albumOpen(v.key);
        moving.current = "open";
      } else if (cur.kind === "album" && v.kind === "albums") {
        albumBack(cur.key);
        moving.current = "back";
      } else {
        pageLeave();
        moving.current = "turn";
      }
    }
    setViewRaw(v);
  };
  useLayoutEffect(() => {
    const m = moving.current;
    moving.current = null;
    const main = document.querySelector<HTMLElement>("main.main");
    if (!m || !main) return;
    if (m === "turn") pageEnter(main);
    else albumArrive(main, m === "open");
  }, [pageKey(view)]); // eslint-disable-line react-hooks/exhaustive-deps
  const [cdDrive, setCdDrive] = useState<CdDriveView | null>(null);
  const [filter, setFilter] = useState<Filter>("all");
  const [sort, setSort] = useState<Sort>("artist");
  const covers = useCovers(library);
  // 検索の曲の候補に使う、ライブラリの曲すべて。ライブラリを読み直したら取り直す。
  const [allSongs, setAllSongs] = useState<SongRow[] | null>(null);
  useEffect(() => {
    if (!library) return;
    api.librarySongs().then((p) => setAllSongs(p.songs), () => setAllSongs(null));
  }, [library]);
  const prompted = useRef(new Set<string>());
  const autoSelected = useRef(false);
  const statusSeq = useRef(0);
  const [pops, setPops] = useState<Pop[]>([]);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [player, setPlayer] = usePlayer();
  // プレイリスト。自分で作ったものは、右クリックの「プレイリストに追加」で入っているかを見るため曲も持っておく。
  const [playlists, setPlaylists] = useState<PlaylistSummary[] | null>(null);
  const [playlistError, setPlaylistError] = useState<string | null>(null);
  const [playlistSongs, setPlaylistSongs] = useState<Record<string, SongRow[]>>({});
  const [autoDialog, setAutoDialog] = useState<{ edit: PlaylistSummary | null } | null>(null);
  // 名前のダイアログ。rename なら名前を変更、そうでなければ作る。album か ids があれば右クリックメニューから開いたので、その曲を入れて作る。
  const [nameDialog, setNameDialog] = useState<{ rename?: PlaylistSummary; album?: string | null; ids?: string[] } | null>(null);
  const [deleteOf, setDeleteOf] = useState<PlaylistSummary | null>(null);
  // 初回ツアー。ライブラリのフォルダーを決めてから、見ていなければ出す。
  const [tour, setTour] = useState(false);
  useEffect(() => {
    if (settings?.library && !tourDone()) setTour(true);
  }, [settings?.library]);
  const [removeOf, setRemoveOf] = useState<DeviceView | null>(null);
  const [removing, setRemoving] = useState(false);
  const [editOf, setEditOf] = useState<{ p: PlaylistSummary; mode: "edit" | "add" } | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [propsOf, setPropsOf] = useState<{ album: string | null; ids: string[]; title: string } | null>(null);
  /** 前に見たとき、つながっていた登録済みの機器。新しくつながったものに気づくため（最初は起動時）。 */
  const connectedBefore = useRef<Set<string> | null>(null);
  const syncRef = useRef<SyncState | null>(null);
  syncRef.current = sync;

  const current = devices?.find((d) => deviceKey(d) === selected) ?? null;
  const syncing = sync !== null && !sync.outcome && !sync.error;

  // ---- 読み込み ----
  const refreshDevices = useCallback(async () => {
    try {
      const ds = await api.listDevices();
      setDevices(ds);
      // 新しくつながった登録済みの機器には、その機器の「接続したとき」の設定で応える。
      const now = new Set(ds.filter((d) => d.connected && d.id && d.settings).map(deviceKey));
      const before = connectedBefore.current;
      connectedBefore.current = now;
      for (const d of ds) {
        const key = deviceKey(d);
        if (now.has(key) && !before?.has(key)) void onConnectedRef.current(d);
      }
      // 外れた機器の通知（同期の内容・容量不足）は閉じる。
      setPops((ps) => ps.filter((p) => (p.kind === "connect" || p.kind === "space" ? now.has(p.key) : true)));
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
    // CD ドライブ（あれば最初の1台）。サイドバーの「CD を取り込む」に出す。
    api.cdDrives().then((ds) => setCdDrive(ds[0] ?? null), console.error);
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

  const toggleFor = async (id: string, key: string, include: boolean) => {
    const s = await api.setAlbumIncluded(id, key, include);
    setSettings(s);
    setDevices((ds) => ds?.map((d) => (d.id === id ? { ...d, settings: s.devices[id] ?? d.settings } : d)) ?? ds);
  };
  const toggleAlbum = (key: string, include: boolean) => {
    if (current?.id) void toggleFor(current.id, key, include);
  };

  const startSync = (skipEncode = false, resume = false) => (current ? startSyncFor(current, skipEncode, resume) : Promise.resolve());
  const startSyncFor = async (dev: DeviceView, skipEncode = false, resume = false) => {
    if (!dev.id || !dev.info) return;
    const target = dev.info.target;
    const id = dev.id;
    // 再開のときは、中止や切断までに送った分を引き継いで、続きから数える。
    const carry = resume && sync && sync.deviceKey === deviceKey(dev) ? sync : null;
    const carriedOk = carry?.okCount ?? 0;
    const carriedBytes = carry?.bytesDone ?? 0;
    setSync({ deviceKey: deviceKey(dev), deviceName: deviceName(dev), albums: [], totalTracks: carry?.totalTracks ?? 0, totalBytes: carry?.totalBytes ?? 0, index: 0, finished: carriedOk, okCount: carriedOk, bytesDone: carriedBytes, curBytes: 0, doneByAlbum: {}, currentAlbum: null, currentTitle: null, encoding: null, outcome: null, error: null, endedAt: null, carriedOk, carriedBytes });
    const un = await api.onSync((e) => {
      setSync((s) => {
        if (!s) return s;
        switch (e.kind) {
          case "started":
            return { ...s, albums: e.albums, totalTracks: e.total_tracks + (s.carriedOk ?? 0), totalBytes: e.total_bytes + (s.carriedBytes ?? 0), startedAt: Date.now(), startedBytes: s.bytesDone };
          case "track":
            return { ...s, index: e.index, currentAlbum: e.album, currentTitle: e.title, encoding: null, pendingBytes: e.bytes, curBytes: 0 };
          case "bytes":
            return { ...s, curBytes: e.done };
          case "encoding":
            return { ...s, encoding: e.tag };
          case "finished":
            return {
              ...s,
              finished: s.finished + 1,
              curBytes: 0,
              okCount: s.okCount + (e.ok ? 1 : 0),
              bytesDone: s.bytesDone + (e.ok ? (s.pendingBytes ?? 0) : 0),
              doneByAlbum: { ...s.doneByAlbum, [e.album]: (s.doneByAlbum[e.album] ?? 0) + 1 },
            };
        }
      });
    });
    try {
      const outcome = await api.startSync(target, id, skipEncode);
      setSync((s) => (s ? { ...s, outcome, endedAt: Date.now() / 1000 } : s));
      // 空き容量などを、同期のあとの値に読み直す。
      void refreshDevices();
    } catch (err) {
      setSync((s) => (s ? { ...s, error: String(err), endedAt: Date.now() / 1000 } : s));
    } finally {
      un();
      setSettings(await api.getSettings());
    }
  };

  // ---- 接続したとき ----
  const onConnected = async (d: DeviceView) => {
    const mode = d.settings?.on_connect ?? "show";
    if (mode === "nothing" || !d.id || !d.info || !d.settings) return;
    const key = deviceKey(d);
    // 同期の途中で外れてつなぎ直したときは、同期の画面が続きを受け持つ。
    if (syncRef.current?.deviceKey === key) return;
    let st: DeviceStatus;
    try {
      st = await api.deviceStatus(d.info.target, d.id, d.info.total_bytes, d.info.free_bytes);
    } catch {
      return; // ライブラリがまだないときなど。機器パネルで知らせる。
    }
    if (st.next_tracks === 0) return;
    const name = deviceName(d);
    const freeAfter = st.free_bytes - st.next_bytes;
    const show = (p: Pop) => setPops((ps) => [...ps.filter((x) => x.key !== key), p]);
    // 設定の「通知：機器を接続したとき」がオフなら、つないだときの通知は出さない（自動の同期は進める）。
    const notify = settings?.notify.connect !== false;
    if (freeAfter < 0) {
      if (notify) show({ kind: "space", key, name, short: bytesText(-freeAfter) });
      return;
    }
    const busy = !!syncRef.current && !syncRef.current.outcome && !syncRef.current.error;
    if (mode === "auto" && !busy && !st.ffmpeg_missing) {
      setSelected(key);
      show({ kind: "auto", key, name });
      void startSyncFor(d);
      return;
    }
    if (!notify) return;
    const addAlbums = Object.values(st.album_states).filter((s) => s === "add").length;
    show({ kind: "connect", key, name, deviceKind: d.settings.kind, addAlbums, addSongs: st.next_tracks, freeAfter: bytesText(freeAfter) });
  };
  const onConnectedRef = useRef(onConnected);
  onConnectedRef.current = onConnected;

  // 自動の同期が終わったら、進み具合の通知を完了の通知に替える。中止や失敗は機器パネルで見せるので閉じる。
  useEffect(() => {
    if (!sync || (!sync.outcome && !sync.error)) return;
    setPops((ps) =>
      ps.flatMap((p): Pop[] => {
        if (p.kind !== "auto" || p.key !== sync.deviceKey) return [p];
        const o = sync.outcome;
        if (!o || o.cancelled || o.disconnected || o.failed.length > 0) return [];
        if (settings?.notify.sync_done === false) return [];
        return [{ kind: "done", key: p.key, name: p.name, added: sync.albums.length, removed: 0 }];
      }),
    );
  }, [sync]);

  const dismissPop = (key: string) => setPops((ps) => ps.filter((p) => p.key !== key));
  const openDevice = (key: string) => {
    if (!syncing || sync?.deviceKey === key) setSelected(key);
  };

  const closeSync = () => {
    setSync(null);
    void refreshDevices();
    void refreshStatus();
  };

  const loadPlaylists = useCallback(async () => {
    try {
      const lists = await api.playlists();
      setPlaylists(lists);
      setPlaylistError(null);
      const mine = lists.filter((p) => !p.rule);
      const songs = await Promise.all(mine.map((p) => api.playlistTracks(p.id).catch(() => [] as SongRow[])));
      setPlaylistSongs(Object.fromEntries(mine.map((p, i) => [p.id, songs[i]])));
    } catch (e) {
      setPlaylistError(String(e));
    }
  }, []);
  useEffect(() => {
    if (library) void loadPlaylists();
  }, [library, loadPlaylists]);

  /** 自分で作ったプレイリストに曲を入れる・外す。album を渡せばアルバムの曲すべて。 */
  const togglePlaylist = async (id: string, album: string | null, ids: string[], include: boolean) => {
    try {
      const cur = playlistSongs[id] ?? [];
      if (include) {
        const add = album ? (await api.albumDetail(album)).tracks.map((x) => x.id) : ids;
        await api.playlistAdd(id, add);
      } else {
        const keep = cur.filter((s) => (album ? s.album_key !== album : !ids.includes(s.id))).map((s) => s.id);
        await api.playlistSetTracks(id, keep);
      }
      await loadPlaylists();
    } catch (e) {
      console.error(e);
    }
    setMenu(null);
  };
  const playlistChecks = (album: string | null, ids: string[]) =>
    (playlists ?? [])
      .filter((p) => !p.rule)
      .map((p) => {
        const songs = playlistSongs[p.id] ?? [];
        const total = album ? (library?.albums.find((a) => a.key === album)?.tracks ?? 0) : ids.length;
        const have = album ? songs.filter((s) => s.album_key === album).length : songs.filter((s) => ids.includes(s.id)).length;
        const checked = total > 0 && have >= total;
        return { label: p.name, checked, onToggle: () => void togglePlaylist(p.id, album, ids, !checked) };
      });

  // ---- 右クリックメニュー ----
  const closeMenu = useCallback(() => setMenu(null), []);
  // 再生と次に再生。album を渡せばアルバムの曲順、ids なら渡した曲。「プレイリストに追加」は自分で作ったプレイリストを並べる。
  const playAnd = (p: Promise<PlayerView>) => void p.then(setPlayer).catch(console.error).finally(() => setMenu(null));
  const playItems = (album: string | null, ids: string[]): MenuItem[] => [
    { icon: "play_arrow", label: t.play, kb: "Enter", onClick: () => playAnd(api.playerPlay(album, ids)) },
    { icon: "queue_play_next", label: t.playNext, onClick: () => playAnd(api.playerPlayNext(album, ids)) },
    {
      icon: "playlist_add",
      label: t.addToPlaylist,
      checks: playlistChecks(album, ids),
      subAction: { icon: "add", label: t.newPlaylistMenu, onClick: () => setNameDialog({ album, ids }) },
    },
  ];
  const playlistMenu = (e: React.MouseEvent, p: PlaylistSummary) => {
    const playIds = async () => (await api.playlistTracks(p.id)).map((s) => s.id);
    setMenu({
      ...menuPoint(e),
      items: [
        { icon: "play_arrow", label: t.play, kb: "Enter", disabled: p.tracks === 0, onClick: () => void playIds().then((ids) => playAnd(api.playerPlay(null, ids))) },
        { icon: "queue_play_next", label: t.playNext, disabled: p.tracks === 0, onClick: () => void playIds().then((ids) => playAnd(api.playerPlayNext(null, ids))) },
      ],
    });
  };
  const albumMenu = (e: React.MouseEvent, key: string) => {
    const album = library?.albums.find((a) => a.key === key);
    if (!album) return;
    const registered = (devices ?? []).filter((d) => d.id && d.settings);
    const checks = registered.map((d) => {
      const s = albumState(key, d, d === current ? status : null);
      const included = s === "in" || s === "add";
      return { label: deviceName(d), checked: included, disabled: syncing, onToggle: () => void toggleFor(d.id!, key, !included).then(() => setMenu(null)) };
    });
    setMenu({
      ...menuPoint(e),
      items: [
        ...playItems(key, []),
        "gap",
        ...(checks.length > 0 ? ([{ icon: "sync", label: t.syncTo, checks }, "gap"] as MenuItem[]) : []),
        { icon: "folder_open", label: t.showInExplorer, onClick: () => void api.reveal(key, []) },
        { icon: "info", label: t.properties, kb: "Alt+Enter", onClick: () => setPropsOf({ album: key, ids: [], title: album.title }) },
      ],
    });
  };
  const trackMenu = (e: React.MouseEvent, id: string, title: string) =>
    setMenu({
      ...menuPoint(e),
      items: [
        ...playItems(null, [id]),
        "gap",
        { icon: "folder_open", label: t.showInExplorer, onClick: () => void api.reveal(null, [id]) },
        { icon: "info", label: t.properties, kb: "Alt+Enter", onClick: () => setPropsOf({ album: null, ids: [id], title }) },
      ],
    });
  // プレイリストの中身の行。曲のメニューに「このプレイリストから外す」を足す。
  const removeAt = async (p: PlaylistSummary, index: number) => {
    try {
      const keep = (playlistSongs[p.id] ?? []).filter((_, i) => i !== index).map((s) => s.id);
      await api.playlistSetTracks(p.id, keep);
      await loadPlaylists();
    } catch (e) {
      console.error(e);
    }
  };
  const playlistRowMenu = (e: React.MouseEvent, p: PlaylistSummary, index: number) => {
    const song = playlistSongs[p.id]?.[index];
    if (!song) return;
    setMenu({
      ...menuPoint(e),
      items: [
        { icon: "play_arrow", label: t.play, kb: "Enter", onClick: () => playAnd(api.playerPlay(null, (playlistSongs[p.id] ?? []).map((s) => s.id), index)) },
        ...playItems(null, [song.id]).slice(1),
        "gap",
        { icon: "playlist_remove", label: t.removeFromPlaylist, kb: "Delete", onClick: () => void removeAt(p, index) },
        "gap",
        { icon: "folder_open", label: t.showInExplorer, onClick: () => void api.reveal(null, [song.id]) },
        { icon: "info", label: t.properties, kb: "Alt+Enter", onClick: () => setPropsOf({ album: null, ids: [song.id], title: song.title }) },
      ],
    });
  };
  const saveName = async (name: string) => {
    const d = nameDialog;
    if (!d) return;
    if (d.rename) {
      await api.playlistRename(d.rename.id, name);
    } else if (d.album !== undefined || d.ids) {
      const ids = d.album ? (await api.albumDetail(d.album)).tracks.map((x) => x.id) : (d.ids ?? []);
      await api.playlistCreate(name, ids);
    } else {
      // 一覧から作ったときは、中身の画面を開いて、続けて「{name}」に追加を開く。
      const made = await api.playlistCreate(name, []);
      setView({ kind: "playlist", id: made.id });
      setEditOf({ p: made, mode: "add" });
    }
    setNameDialog(null);
    await loadPlaylists();
  };
  const deletePlaylist = async () => {
    if (!deleteOf) return;
    setDeleting(true);
    try {
      await api.playlistDelete(deleteOf.id);
      if (view.kind === "playlist" && view.id === deleteOf.id) setView({ kind: "playlists" });
      setDeleteOf(null);
      await loadPlaylists();
    } catch (e) {
      console.error(e);
    }
    setDeleting(false);
  };
  const deviceMenu = (e: React.MouseEvent, d: DeviceView) => {
    const key = deviceKey(d);
    const ready = d.connected && !!d.id && !!d.settings && !syncing;
    setMenu({
      ...menuPoint(e),
      items: [
        { icon: "sync", label: t.sync, disabled: !ready, onClick: () => { setSelected(key); void startSyncFor(d); } },
        { icon: "fact_check", label: t.reviewSync, disabled: !ready, onClick: () => { setSelected(key); if (view.kind === "cd" || view.kind === "settings") setView({ kind: "albums" }); } },
        "gap",
        { icon: "tune", label: t.deviceSettingsMenu, disabled: syncing, onClick: () => setRegistering({ device: d, mode: d.settings ? "edit" : "new" }) },
        ...(d.id && d.settings ? (["gap", { icon: "delete", label: t.removeDeviceMenu, disabled: syncing, onClick: () => setRemoveOf(d) }] as MenuItem[]) : []),
      ],
    });
  };

  const syncHere = sync && current && sync.deviceKey === deviceKey(current);
  const openAlbum = view.kind === "album" ? library?.albums.find((a) => a.key === view.key) : undefined;
  const openPlaylist = view.kind === "playlist" ? playlists?.find((p) => p.id === view.id) : undefined;
  // CD の取り込みでは機器パネルを使わないので閉じる（ほかの画面に戻ると開く）。
  const panelOpen = !!current && view.kind !== "cd";

  // 最低幅は機器パネルを開いているかで変える。本文の上の並び（絞り込みと並び順）が1行に収まる幅。
  // パネルを開いたときにウィンドウがそれより狭ければ、その幅まで広げる。
  useEffect(() => {
    const minW = panelOpen ? MIN_WIDTH_PANEL : MIN_WIDTH;
    const win = getCurrentWindow();
    void (async () => {
      await win.setMinSize(new LogicalSize(minW, MIN_HEIGHT));
      if (await win.isMaximized()) return;
      const scale = await win.scaleFactor();
      const size = (await win.innerSize()).toLogical(scale);
      if (size.width < minW) await win.setSize(new LogicalSize(minW, size.height));
    })().catch(console.error);
  }, [panelOpen]);

  return (
    <div className="app">
      <HoloDefs />
      {/* 上のバーは Windows のタイトルバーの代わり。何もない所をドラッグで移動、ダブルクリックで最大化 */}
      <header className="topbar" data-tauri-drag-region>
        <span className="logo" data-tauri-drag-region>{t.appName}</span>
        <div className="mid" data-tauri-drag-region>
          <SearchSongs
            query={query}
            songs={allSongs}
            covers={covers}
            onOpen={(x) => setView({ kind: "album", key: x.album_key })}
            onPlay={(x) => void api.playerPlay(null, [x.id]).then(setPlayer).catch(console.error)}
            onMenu={(e, x) => trackMenu(e, x.id, x.title)}
          >
            <Field bare className="search" icon="search" value={query} placeholder={t.search} label={t.searchLabel} type="search" onChange={(q) => {
              setQuery(q);
              if (view.kind !== "albums") setView({ kind: "albums" });
            }} />
          </SearchSongs>
        </div>
        <div className="end" data-tauri-drag-region>
          <IconButton icon="refresh" label={t.reload} disabled={syncing || !settings?.library} onClick={() => void loadLibrary(true)} />
          <IconButton icon="settings" label={t.settings} on={view.kind === "settings"} onClick={() => setView({ kind: "settings" })} />
          <WindowButtons />
        </div>
      </header>

      <div className={panelOpen ? "body with-panel" : "body"}>
        {panelOpen && current && (
          <div className={current.connected ? "c-dir" : "c-dir off"} aria-hidden="true">
            <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
              <path d="M5.5 12H18.5M13 6.5L18.5 12L13 17.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
            </svg>
          </div>
        )}

        <nav className="side">
          <div className="grp" data-tour="library">
            <span className="t-cap">LIBRARY</span>
            <button type="button" className="nav-a" aria-current={view.kind === "albums" || view.kind === "album" ? "page" : undefined} onClick={() => setView({ kind: "albums" })}>
              <Icon name="album" />
              {t.albums}
            </button>
            <button type="button" className="nav-a" aria-current={view.kind === "playlists" || view.kind === "playlist" ? "page" : undefined} onClick={() => setView({ kind: "playlists" })}>
              <Icon name="queue_music" />
              {t.playlists}
            </button>
            {cdDrive && (
              <button type="button" className="nav-a" data-tour="cd" aria-current={view.kind === "cd" ? "page" : undefined} onClick={() => setView({ kind: "cd" })}>
                <Icon name="input" />
                {t.importCd}
                <span style={{ flex: 1 }} />
                <span className="mute" style={{ fontSize: 12 }}>{cdDrive.drive}</span>
              </button>
            )}
          </div>
          <div className="grp" data-tour="devices">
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
              const seenAt = d.settings?.last_seen?.at;
              const sub = isSyncing ? t.syncingPct(syncPct(sync!)) : !d.settings ? t.notSetUp : !d.connected && seenAt ? t.connectedAgo(when(seenAt)) : null;
              const label = d.connected ? kind : `${kind} · ${t.notConnected}`;
              return (
                <button
                  key={key}
                  type="button"
                  className="nav-a dev"
                  aria-current={key === selected ? "page" : undefined}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    deviceMenu(e, d);
                  }}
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
          <Player view={player} onChange={setPlayer} />
        </nav>

        {view.kind === "playlists" ? (
          <Playlists
            lists={playlists}
            error={playlistError}
            covers={covers}
            onNewAuto={() => setAutoDialog({ edit: null })}
            onNew={() => setNameDialog({})}
            onOpen={(p) => (p.rule ? setAutoDialog({ edit: p }) : setView({ kind: "playlist", id: p.id }))}
            onMenu={playlistMenu}
          />
        ) : view.kind === "playlist" && openPlaylist ? (
          <PlaylistDetail
            playlist={openPlaylist}
            songs={playlistSongs[openPlaylist.id]}
            covers={covers}
            playingId={player?.id ?? null}
            onBack={() => setView({ kind: "playlists" })}
            onEdit={() => setEditOf({ p: openPlaylist, mode: "edit" })}
            onRename={() => setNameDialog({ rename: openPlaylist })}
            onDelete={() => setDeleteOf(openPlaylist)}
            onPlay={(i) => void api.playerPlay(null, (playlistSongs[openPlaylist.id] ?? []).map((s) => s.id), i).then(setPlayer).catch(console.error)}
            onRemove={(i) => void removeAt(openPlaylist, i)}
            onMenu={(e, i) => playlistRowMenu(e, openPlaylist, i)}
            onProps={(i) => {
              const s = playlistSongs[openPlaylist.id]?.[i];
              if (s) setPropsOf({ album: null, ids: [s.id], title: s.title });
            }}
          />
        ) : view.kind === "settings" && settings ? (
          <SettingsPage
            settings={settings}
            devices={devices ?? []}
            onChange={setSettings}
            onChooseLibrary={chooseLibrary}
            onEditDevice={(d) => setRegistering({ device: d, mode: "edit" })}
            onTour={() => {
              setView({ kind: "albums" });
              setTour(true);
            }}
          />
        ) : view.kind === "cd" && cdDrive ? (
          <CdImport drive={cdDrive.drive} product={cdDrive.name} hasLibrary={!!settings?.library} lookup={settings?.cd.lookup !== false} onImported={() => void loadLibrary(true)} />
        ) : view.kind === "album" && openAlbum ? (
          <AlbumDetail
            album={openAlbum}
            cover={covers[openAlbum.key]}
            devices={devices ?? []}
            current={current}
            status={status}
            busy={syncing}
            onBack={() => setView({ kind: "albums" })}
            onToggle={(id, key, include) => void toggleFor(id, key, include)}
            onMenu={(e, id, title) => (id ? trackMenu(e, id, title) : albumMenu(e, openAlbum.key))}
            onProps={(id, title) => setPropsOf(id ? { album: null, ids: [id], title } : { album: openAlbum.key, ids: [], title })}
            onPlay={(i) => void api.playerPlay(openAlbum.key, [], i).then(setPlayer).catch(console.error)}
            playingId={player?.id ?? null}
          />
        ) : (
          <Library
            library={library}
            libState={libState}
            libError={libError}
            query={query}
            device={current}
            status={status}
            sync={syncHere ? sync : null}
            covers={covers}
            filter={filter}
            sort={sort}
            hasLibraryFolder={!!settings?.library}
            libraryPath={settings?.library ?? null}
            onFilter={setFilter}
            onSort={setSort}
            onOpen={(key) => setView({ kind: "album", key })}
            onChooseLibrary={chooseLibrary}
            onReload={() => void loadLibrary(true)}
            onToggle={toggleAlbum}
            onAlbumMenu={albumMenu}
            onAlbumProps={(key) => {
              const a = library?.albums.find((x) => x.key === key);
              if (a) setPropsOf({ album: key, ids: [], title: a.title });
            }}
          />
        )}

        {panelOpen &&
          current &&
          (syncHere ? (
            <SyncPanel sync={sync} device={current} onCancel={() => { setSync((s) => (s ? { ...s, canceling: true } : s)); void api.cancelSync(); }} onClose={closeSync} onResume={() => void startSync(false, true)} onDecline={() => setSync((s) => (s?.outcome ? { ...s, outcome: { ...s.outcome, disconnected: false, cancelled: true } } : s))} />
          ) : (
            <DevicePanel
              device={current}
              status={status}
              statusError={statusError}
              busy={syncing}
              onSync={startSync}
              onEdit={() => setRegistering({ device: current, mode: current.settings ? "edit" : "new" })}
              onSettings={() => setView({ kind: "settings" })}
            />
          ))}
      </div>

      <Pops
        pops={pops}
        busy={syncing}
        progress={(key) =>
          sync && sync.deviceKey === key && !sync.outcome && !sync.error
            ? { pct: syncPct(sync), done: sync.finished, total: sync.totalTracks, title: sync.currentTitle, canceling: !!sync.canceling }
            : null
        }
        onSync={(key) => {
          const d = devices?.find((x) => deviceKey(x) === key);
          dismissPop(key);
          if (!d) return;
          setSelected(key);
          void startSyncFor(d);
        }}
        onReview={(key) => {
          // 機器パネル（同期中なら同期の画面）を開く。同じ内容がパネルに出るので通知は閉じる。
          openDevice(key);
          dismissPop(key);
        }}
        onChangeItems={(key) => {
          openDevice(key);
          setView({ kind: "albums" });
          dismissPop(key);
        }}
        onCancelSync={() => {
          setSync((s) => (s ? { ...s, canceling: true } : s));
          void api.cancelSync();
        }}
        onDismiss={dismissPop}
      />

      {menu && <ContextMenu menu={menu} onClose={closeMenu} />}

      {autoDialog && (
        <AutoPlaylistDialog
          edit={autoDialog.edit}
          covers={covers}
          onClose={() => setAutoDialog(null)}
          onSaved={() => {
            setAutoDialog(null);
            void loadPlaylists();
          }}
        />
      )}
      {nameDialog && <PlaylistNameDialog rename={nameDialog.rename} onClose={() => setNameDialog(null)} onSave={saveName} />}
      {editOf && (
        <PlaylistEditDialog
          mode={editOf.mode}
          playlist={editOf.p}
          songs={playlistSongs[editOf.p.id] ?? []}
          albums={sortAlbums(library?.albums ?? [], sort)}
          covers={covers}
          onClose={() => setEditOf(null)}
          onSaved={() => {
            setEditOf(null);
            void loadPlaylists();
          }}
        />
      )}
      {tour && <Tour onClose={() => setTour(false)} />}
      {removeOf && (
        <ConfirmPop
          icon="delete"
          title={t.removeDeviceConfirm(deviceName(removeOf))}
          sub={t.removeDeviceSub}
          action={t.removeDeviceBtn}
          busy={removing}
          onClose={() => setRemoveOf(null)}
          onConfirm={async () => {
            setRemoving(true);
            try {
              setSettings(await api.removeDevice(removeOf.id!));
              setRemoveOf(null);
              await refreshDevices();
            } catch (e) {
              console.error(e);
            }
            setRemoving(false);
          }}
        />
      )}
      {deleteOf && <DeletePlaylistPop name={deleteOf.name} busy={deleting} onDelete={() => void deletePlaylist()} onClose={() => setDeleteOf(null)} />}
      {propsOf && (
        <PropsDialog
          album={propsOf.album}
          ids={propsOf.ids}
          title={propsOf.title}
          onClose={() => setPropsOf(null)}
          onSaved={() => void loadLibrary(true)}
        />
      )}

      {registering && (
        <RegisterDialog
          device={registering.device}
          mode={registering.mode}
          onClose={() => setRegistering(null)}
          onIgnore={async (stableId, name) => {
            setSettings(await api.ignoreDevice(stableId, name));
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
    </div>
  );
}
