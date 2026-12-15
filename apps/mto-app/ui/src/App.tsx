// 画面の骨組み（新しい構成）。上のバー（ロゴ・検索・設定）、真ん中にホーム（ほかの画面もここに出す）、
// 右に機器のパネル（つながっている機器があるとき）、下に再生のバー。
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { albumArrive, albumBack, albumOpen, hasCard, pageEnter, pageLeave, pageRoot, playerArrive, restoreScroll, playerBack, playerLeave, playerOpen } from "./motion";
import { currentWindow, LogicalSize, openDialog } from "./host";
import { api, osNotify, type CdDriveView, type DeviceStatus, type DeviceView, type LibraryView, type NewSongs, type PlayerView, type ChargingPhone, type PairView, type PlaylistSummary, type ScanProgress, type Settings, type SongRow } from "./api";
import { Playlists } from "./Playlists";
import { AutoPlaylistDialog } from "./AutoPlaylistDialog";
import { SearchSongs } from "./SearchSongs";
import { DeletePlaylistPop, PlaylistDetail, PlaylistEditDialog } from "./PlaylistDetail";
import { usePlayer } from "./Player";
import { PlayBar } from "./PlayBar";
import { AlbumCard, Home } from "./Home";
import { NowPlaying } from "./NowPlaying";
import { Artist } from "./Artist";
import { Button, ConfirmPop, Field, HoloDefs, Icon, IconButton, type IconName } from "./ui";
import { Library, albumState, sortAlbums, useCovers, type Sort } from "./Library";
import { ContextMenu, menuPoint, type MenuItem, type MenuState } from "./Menu";
import { PropsDialog } from "./PropsDialog";
import { setKnownArtists } from "./format";
import { AlbumDetail } from "./AlbumDetail";
import { MixDetail } from "./MixDetail";
import { SettingsPage, type Tab as SettingsTab } from "./SettingsPage";
import { DevicePanel } from "./DevicePanel";
import { NewSongsReview } from "./NewSongsReview";
import { DoneCard, ResultCard, resultState, SyncPanel, syncCleanDone, syncPct, syncWaiting, WaitCard, type SyncState } from "./SyncView";
import { LinkDialog, PairDialog } from "./LinkDialog";
import { RegisterDialog } from "./RegisterDialog";
import { WindowButtons } from "./WindowButtons";
import { Pops, type Pop } from "./Pops";
import { CdImport, type CdCtl, type CdStatus } from "./CdImport";
import { bytesText, count } from "./format";
import { kindIcon, t } from "./text";

/** ウィンドウの最低の大きさ（tauri.conf.json の minWidth / minHeight と同じ）と、機器パネルを開いているときの最低幅。 */
const MIN_WIDTH = 960;
/** これより狭いと、機器の欄を右半分に分けずに重ねて出す。 */
const NARROW = "(max-width: 1199px)";
const MIN_HEIGHT = 600;

type View =
  | { kind: "albums" }
  | { kind: "album"; key: string }
  | { kind: "settings"; start?: SettingsTab }
  | { kind: "cd" }
  | { kind: "playlists" }
  | { kind: "playlist"; id: string }
  | { kind: "list"; title: string; keys: string[] }
  | { kind: "mix"; title: string; ids: string[]; shuffle: boolean }
  /** 再生中の画面。開く前の画面の上にせり上がり、閉じるとそこへ戻る（画面の移り方の板の 3）。 */
  | { kind: "now" }
  | { kind: "artist"; name: string };
/** ホームのカードの印（motion.ts の cards）。ジャケットが動く画面だけ。 */
const cardKey = (v: View): string | null => (v.kind === "album" ? v.key : v.kind === "playlist" ? `playlist:${v.id}` : v.kind === "mix" ? `mix:${v.title}` : null);
/** カードが並ぶ画面。ここへ戻るときは、大きなジャケットが元のカードへ縮んで戻る。 */
const CARD_PAGES = new Set<View["kind"]>(["albums", "list", "artist", "playlists"]);
const pageKey = (v: View) => (v.kind === "album" ? `album:${v.key}` : v.kind === "artist" ? `artist:${v.name}` : v.kind === "playlist" ? `playlist:${v.id}` : v.kind === "list" ? `list:${v.title}` : v.kind === "mix" ? `mix:${v.title}` : v.kind);

const deviceKey = (d: DeviceView) => d.id ?? d.info?.target ?? "";
const deviceName = (d: DeviceView) => d.settings?.name ?? d.info?.device_name ?? "";

export function App() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [favorites, setFavorites] = useState<Set<string>>(new Set());
  useEffect(() => void api.favorites().then((ids) => setFavorites(new Set(ids)), () => undefined), []);
  const settingsRef = useRef(settings);
  settingsRef.current = settings;
  const [devices, setDevices] = useState<DeviceView[] | null>(null);
  const [library, setLibrary] = useState<LibraryView | null>(null);
  // アルバムアーティストの名前は、区切りの言葉を含んでいても 1 人として扱う（format.ts の artistParts）。
  useMemo(() => library && setKnownArtists(library.albums.map((a) => a.artist)), [library]);
  const [libState, setLibState] = useState<"idle" | "loading" | "error">("idle");
  const [libError, setLibError] = useState<string | null>(null);
  const [scan, setScan] = useState<ScanProgress | null>(null);
  useEffect(() => {
    const un = api.onLibraryScan(setScan);
    return () => void un.then((f) => f());
  }, []);
  const [selected, setSelected] = useState<string | null>(null);
  const [status, setStatus] = useState<DeviceStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [sync, setSync] = useState<SyncState | null>(null);
  const [registering, setRegistering] = useState<{ device: DeviceView; mode: "new" | "edit" } | null>(null);
  const [view, setViewRaw] = useState<View>({ kind: "albums" });
  // 画面を移るときの動き：一覧とアルバムの間はコンティニュアム、再生中の画面は下のバーから広がり縮む、ほかはターンスタイル（motion.ts）。
  const viewRef = useRef(view);
  viewRef.current = view;
  const moving = useRef<"turn" | "open" | "back" | "np-open" | "np-close" | null>(null);
  // 来た道。画面を移るたびに今の画面を積み、「戻る」（左上のボタン・Esc・Alt+←・マウスの戻るボタン）で 1 つ戻す。
  // ホームへ行くと空にする。how："push" 進む、"replace" 積まずに置き換える（消した画面から出るとき）、"back" 戻る。
  // 積むときは、その画面のスクロール位置も覚えておき、戻ったときに戻す。
  const history = useRef<{ v: View; y: number }[]>([]);
  const restoreY = useRef<number | null>(null);
  const scroller = () =>
    [...document.querySelectorAll<HTMLElement>(".body .paged > .main, .body .paged > .pg, .body main.main, .body .paged")].find((e) => /auto|scroll/.test(getComputedStyle(e).overflowY)) ?? null;
  const setView = (v: View, how: "push" | "replace" | "back" = "push") => {
    const cur = viewRef.current;
    if (v.kind === "albums") history.current = [];
    // 再生中の画面は重なっているだけなので積まない（そこから進んだ先で戻ると、その下にあった画面へ戻る）。
    else if (how === "push" && pageKey(cur) !== pageKey(v) && cur.kind !== "now") {
      history.current.push({ v: cur, y: scroller()?.scrollTop ?? 0 });
      if (history.current.length > 50) history.current.shift();
    } else if (how === "push" && cur.kind === "now") {
      // 再生中の画面から、その下にあった画面そのものへ移るときは、同じ画面が 2 つ積まれないようにする。
      const top = history.current[history.current.length - 1];
      if (top && pageKey(top.v) === pageKey(v)) history.current.pop();
    }
    if (pageKey(cur) !== pageKey(v)) {
      if (v.kind === "now") {
        playerOpen();
        moving.current = "np-open";
      } else if (cur.kind === "now") {
        playerLeave();
        moving.current = "np-close";
      } else if (cardKey(v) && how !== "back" && hasCard(cardKey(v)!)) {
        // アルバム・まとめ・プレイリストは、押したカードのジャケットが開いた画面の大きなジャケットへ動く。
        // カードの並ぶ画面（ホーム・すべて見る・アーティスト・プレイリスト一覧）のどこから開いても同じ。
        albumOpen(cardKey(v)!);
        moving.current = "open";
      } else if (cardKey(cur) && how === "back" && CARD_PAGES.has(v.kind)) {
        albumBack(cardKey(cur)!);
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
    const y = restoreY.current;
    restoreY.current = null;
    if (y !== null) {
      const sc = scroller();
      if (sc) restoreScroll(sc, y);
    }
    if (m === "np-open") {
      const root = document.querySelector<HTMLElement>(".stg");
      if (root) playerArrive(root);
      return;
    }
    if (m === "np-close") {
      playerBack();
      return;
    }
    const main = pageRoot();
    if (!m || !main) return;
    if (m === "turn") pageEnter(main);
    else albumArrive(main, m === "open");
  }, [pageKey(view)]); // eslint-disable-line react-hooks/exhaustive-deps
  const [cdDrive, setCdDrive] = useState<CdDriveView | null>(null);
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
  // CD の取り込み：画面を離れても続ける。そのあいだは右下のポップに様子を出す。
  const [cdStatus, setCdStatus] = useState<CdStatus | null>(null);
  const [cdPopHidden, setCdPopHidden] = useState(false);
  const cdCtl = useRef<CdCtl | null>(null);
  useEffect(() => setCdPopHidden(false), [cdStatus?.kind]);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [player, setPlayer] = usePlayer();
  // 今流しているアルバムやプレイリストの名前（再生中の画面の「{name} から」）。
  const [playFrom, setPlayFrom] = useState<string | null>(null);
  // プレイリスト。自分で作ったものは、右クリックの「プレイリストに追加」で入っているかを見るため曲も持っておく。
  const [playlists, setPlaylists] = useState<PlaylistSummary[] | null>(null);
  const [playlistError, setPlaylistError] = useState<string | null>(null);
  const [playlistSongs, setPlaylistSongs] = useState<Record<string, SongRow[]>>({});
  // forDevice：機器の欄の「追加…」から作ったとき、その機器に入れる。
  const [autoDialog, setAutoDialog] = useState<{ edit: PlaylistSummary | null; forDevice?: string } | null>(null);
  // 名前のダイアログ。rename なら名前を変更、そうでなければ作る。album か ids があれば右クリックメニューから開いたので、その曲を入れて作る。
  /** 名前を直しているプレイリスト（作った直後もここに入れて、名前を選んだ状態で開く）。 */
  const [renaming, setRenaming] = useState<string | null>(null);
  const [deleteOf, setDeleteOf] = useState<PlaylistSummary | null>(null);
  const [removeOf, setRemoveOf] = useState<DeviceView | null>(null);
  const [removing, setRemoving] = useState(false);
  const [editOf, setEditOf] = useState<{ p: PlaylistSummary; mode: "edit" | "add" } | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [propsOf, setPropsOf] = useState<{ album: string | null; ids: string[]; title: string } | null>(null);
  /** 前に見たとき、つながっていた登録済みの機器。新しくつながったものに気づくため（最初は起動時）。 */
  const connectedBefore = useRef<Set<string> | null>(null);
  const syncRef = useRef<SyncState | null>(null);
  /** 同期待ちの機器（2台目から）。 */
  const [syncQueue, setSyncQueue] = useState<string[]>([]);
  syncRef.current = sync;

  const current = devices?.find((d) => deviceKey(d) === selected) ?? null;
  const narrow = useMedia(NARROW);
  const [panelHidden, setPanelHidden] = useState(false);
  // 別の機器に替わったら、狭いときも機器の欄をまた開く。
  useEffect(() => setPanelHidden(false), [selected]);
  // 充電のためだけにつないだスマホ（上のバーの札）。
  const [charging, setCharging] = useState<ChargingPhone[]>([]);
  const [chargingOpen, setChargingOpen] = useState<string | null>(null);
  const lookCharging = useCallback(() => void api.chargingPhones().then(setCharging, () => setCharging([])), []);
  useEffect(() => {
    lookCharging();
    const h = window.setInterval(lookCharging, 5000);
    return () => window.clearInterval(h);
  }, [lookCharging]);
  // MTO Link を入れる（QR コード）のダイアログを出しているスマホ。
  const [linkFor, setLinkFor] = useState<ChargingPhone | null>(null);
  // MTP でつないだ Android（新しい機器の登録から「MTO Link を入れる…」）。値は送り先（target）。
  const [linkMtp, setLinkMtp] = useState<string | null>(null);
  const [usbBusy, setUsbBusy] = useState(false);
  // MTO Link とペアにしているところ（PC に数字を出す）。
  const [pairing, setPairing] = useState<PairView | null>(null);
  useEffect(() => {
    // 数字はアプリの中のダイアログに出す。アプリが前に出ていなければ、Windows の通知にも出す（数字が変わったときだけ）。
    let shown = "";
    const a = api.onAoaPair((p) => {
      setPairing(p);
      if (p.code !== shown) {
        shown = p.code;
        osNotify(`pair:${p.serial}`, t.pairTitle(p.name || t.phone), `${p.code.slice(0, 3)} ${p.code.slice(3)} · ${t.pairHint}`);
      }
    });
    const b = api.onAoaPairEnd((serial) => {
      shown = "";
      setPairing((p) => (p?.serial === serial ? null : p));
      void api.osNotifyHide(`pair:${serial}`).catch(() => undefined);
    });
    return () => {
      void a.then((u) => u());
      void b.then((u) => u());
    };
  }, []);
  useEffect(() => {
    if (!chargingOpen) return;
    const close = (e: PointerEvent) => !(e.target as Element).closest(".chip, .cpop") && setChargingOpen(null);
    window.addEventListener("pointerdown", close);
    return () => window.removeEventListener("pointerdown", close);
  }, [chargingOpen]);
  const syncing = sync !== null && !sync.outcome && !sync.error;

  // ---- 読み込み ----
  // 一覧の読み直しは重なることがある（MTO Link は、つなぎ始めとつなぎ終わりの 2 回）。切り替え中のスマホを
  // 調べる前の回は遅れて返るので、あとから始めた回の答えだけを使う（古い一覧で上書きして、スマホが消えないように）。
  const refreshSeq = useRef(0);
  const refreshDevices = useCallback(async () => {
    const seq = ++refreshSeq.current;
    try {
      const ds = await api.listDevices();
      if (seq !== refreshSeq.current) return;
      setDevices(ds);
      // 新しくつながった登録済みの機器には、その機器の「接続したとき」の設定で応える。
      const now = new Set(ds.filter((d) => d.connected && d.id && d.settings).map(deviceKey));
      const before = connectedBefore.current;
      connectedBefore.current = now;
      for (const d of ds) {
        const key = deviceKey(d);
        if (now.has(key) && !before?.has(key)) void onConnectedRef.current(d);
      }
      // 最初の一度だけ、つながっている登録済みの機器を選んでおく。
      const first = autoSelected.current ? undefined : ds.find((d) => d.connected && d.settings);
      if (first) autoSelected.current = true;
      // 外した機器の欄は閉じ、ほかにつながっている機器があればそちらを出す（同期中に外れたときは結果を見せるため残す）。
      const gone = new Set([...(before ?? [])].filter((k) => !now.has(k)));
      const s = syncRef.current;
      const busyKey = s && !s.outcome && !s.error ? s.deviceKey : null;
      const other = ds.find((d) => d.connected && d.settings);
      setSelected((cur) => {
        if (cur && gone.has(cur) && cur !== busyKey) return other ? deviceKey(other) : null;
        return cur && ds.some((d) => deviceKey(d) === cur) ? cur : first ? deviceKey(first) : null;
      });
      // 登録の画面を出したまま機器を外したら、その画面も閉じる。
      setRegistering((r) => {
        const sid = r?.mode === "new" ? r.device.info?.stable_id : undefined;
        return sid && !ds.some((d) => d.connected && d.info?.stable_id === sid) ? null : r;
      });
      // 登録していない機器が新しくつながったら、一度だけ登録の画面を出す。
      const fresh = ds.find((d) => d.connected && !d.settings && d.info && !prompted.current.has(d.info.stable_id));
      if (fresh?.info) {
        prompted.current.add(fresh.info.stable_id);
        setRegistering((r) => r ?? { device: fresh, mode: "new" });
        if (settingsRef.current?.notify.connect !== false) {
          osNotify(`new:${fresh.info.stable_id}`, t.ntNewDevice(deviceName(fresh)), "", [{ id: "register", label: t.setUp }, { id: "ignore", label: t.ntDontRegister }]);
        }
      }
    } catch (e) {
      console.error(e);
      setDevices((d) => d ?? []);
    }
  }, []);

  // 増えた曲（ライブラリのフォルダーにほかの方法で入った曲）。調べ終わったらホームにカードを出す。
  const [newSongs, setNewSongs] = useState<NewSongs | null>(null);
  /** 増えた曲の確認（右半分）で見ている番号。 */
  const [reviewAt, setReviewAt] = useState<number | null>(null);
  /** 同期の内容を確認している機器（機器の欄に、同期の前の一覧を出す）。 */
  const [previewKey, setPreviewKey] = useState<string | null>(null);
  const refreshNew = useCallback(async () => {
    try {
      let v = await api.newSongs();
      // 増えた曲か、まだ調べていない曲名の分からない盤があれば調べる。
      if (v.discs || v.albums.some((a) => a.status === "pending")) {
        v = await api.lookupNewSongs();
        // 当てはめた情報でアルバムの名前が変わる。
        if (v.applied) setLibrary(await api.loadLibrary(false));
      }
      setNewSongs(v.albums.length > 0 ? v : null);
    } catch (e) {
      console.error(e);
    }
  }, []);

  /** quiet のときは「読み込み中」のカードを出さずに読み直す（起動したときの読み直し）。 */
  const loadLibrary = useCallback(async (force: boolean, quiet = false) => {
    setScan(null);
    if (!quiet) setLibState("loading");
    setLibError(null);
    try {
      setLibrary(await api.loadLibrary(force));
      setLibState("idle");
      void refreshNew();
      return true;
    } catch (e) {
      setLibError(String(e));
      setLibState("error");
      return false;
    }
  }, [refreshNew]);

  useEffect(() => {
    api.getSettings().then((s) => {
      setSettings(s);
      // 控えがあればすぐ出し、設定によってはそのあと黙って読み直す。
      if (s.library) void loadLibrary(false).then((ok) => ok && s.scan?.on_start !== false && loadLibrary(true, true));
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
  const setSongFor = async (id: string, song: string, include: boolean) => {
    const s = await api.setSongIncluded(id, song, include);
    setSettings(s);
    setDevices((ds) => ds?.map((d) => (d.id === id ? { ...d, settings: s.devices[id] ?? d.settings } : d)) ?? ds);
  };
  const setDeviceLists = async (id: string, ids: string[]) => {
    const s = await api.setDevicePlaylists(id, [...new Set(ids)]);
    setSettings(s);
    setDevices((ds) => ds?.map((d) => (d.id === id ? { ...d, settings: s.devices[id] ?? d.settings } : d)) ?? ds);
  };
  // 機器の欄の「追加…」：まだ入れていない自動更新プレイリストと、新しく作る。
  const addAutoMenu = (e: React.MouseEvent, d: DeviceView) => {
    if (!d.id || !d.settings) return;
    const id = d.id;
    const have = d.settings.playlists ?? [];
    const rest = (playlists ?? []).filter((p) => p.rule && !have.includes(p.id));
    setMenu({
      ...menuPoint(e),
      items: [
        ...rest.map((p): MenuItem => ({ icon: "autorenew", label: p.name, onClick: () => void setDeviceLists(id, [...have, p.id]) })),
        ...(rest.length > 0 ? (["gap"] as MenuItem[]) : []),
        { icon: "add", label: t.newAutoAlbum, onClick: () => setAutoDialog({ edit: null, forDevice: id }) },
      ],
    });
  };
  const autoOnDeviceMenu = (e: React.MouseEvent, d: DeviceView, p: PlaylistSummary) => {
    if (!d.id || !d.settings) return;
    const id = d.id;
    const have = d.settings.playlists ?? [];
    setMenu({
      ...menuPoint(e),
      items: [
        { icon: "tune", label: t.editItem, onClick: () => setAutoDialog({ edit: p }) },
        "gap",
        { icon: "remove", label: t.removeFromDevice, disabled: syncing, onClick: () => void setDeviceLists(id, have.filter((x) => x !== p.id)) },
      ],
    });
  };

  // 同期の画面のボタン（同期・続きから・変換しない曲だけ）：利用者が押したので、MTO Link でも数えずに始める。
  const startSync = (skipEncode = false, resume = false) => (current ? startSyncFor(current, skipEncode, resume, true) : Promise.resolve());
  /** now: MTO Link のスマホで、待たずに始める（「今すぐ同期」を押した）。 */
  const startSyncFor = async (dev: DeviceView, skipEncode = false, resume = false, now = false) => {
    if (!dev.id || !dev.info) return;
    // ほかの機器を同期しているときは、同期待ちに並べる（終わったら順に始める）。
    const run = syncRef.current;
    if (run && !run.outcome && !run.error && run.deviceKey !== deviceKey(dev)) {
      const k = deviceKey(dev);
      setSyncQueue((q) => (q.includes(k) ? q : [...q, k]));
      return;
    }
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
          case "waiting":
            return { ...s, wait: e.wait };
          case "started":
            return { ...s, wait: undefined, albums: e.albums, totalTracks: e.total_tracks + (s.carriedOk ?? 0), totalBytes: e.total_bytes + (s.carriedBytes ?? 0), startedAt: Date.now(), startedBytes: s.bytesDone };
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
      const outcome = await api.startSync(target, id, skipEncode, now);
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
    // MTO Link のスマホは、スマホの画面で数えてから同期する（「今回は同期しない」もスマホで選べる）。
    const aoa = d.info?.transport === "aoa";
    const mode = aoa && d.settings?.on_connect !== "nothing" ? "auto" : (d.settings?.on_connect ?? "show");
    if (mode === "nothing" || !d.id || !d.info || !d.settings) return;
    const key = deviceKey(d);
    // 同期の途中で外れてつなぎ直したときは、同期の画面が続きを受け持つ。
    // 終わった同期の結果が残っているだけなら、それを閉じて今の様子を出す。
    const last = syncRef.current;
    if (last?.deviceKey === key) {
      if ((!last.outcome && !last.error) || last.outcome?.disconnected) return;
      setSync(null);
    }
    let st: DeviceStatus;
    try {
      st = await api.deviceStatus(d.info.target, d.id, d.info.total_bytes, d.info.free_bytes);
    } catch {
      // ライブラリがまだないときなど。理由は機器の欄で知らせる。
      showDevice(key);
      return;
    }
    // 同期するものがなくても、つないだ機器の欄は出す（通知は出さない）。
    if (st.next_tracks === 0 && !st.remove_tracks && !st.playlists_pending) {
      showDevice(key);
      return;
    }
    const name = deviceName(d);
    const freeAfter = st.free_bytes - st.next_bytes + (st.remove_bytes ?? 0);
    // 画面の中には通知を出さず、右半分にその機器を出す（同期の内容・空きの不足・同期の様子はそこで見せる）。
    // Windows の通知は、アプリが前に出ていないときだけ（設定の「通知：機器を接続したとき」がオフなら出さない）。
    const notify = settings?.notify.connect !== false;
    if (freeAfter < 0) {
      showDevice(key);
      if (notify) osNotify(`dev:${key}`, t.ntFailed(name), t.deviceFull, [{ id: "open", label: t.ntOpen }]);
      return;
    }
    const busy = !!syncRef.current && !syncRef.current.outcome && !syncRef.current.error;
    if (mode === "auto" && busy && !st.ffmpeg_missing) {
      // ほかの機器を同期しているあいだは、同期待ちに並べる。
      setSyncQueue((q) => (q.includes(key) ? q : [...q, key]));
      return;
    }
    if (mode === "auto" && !busy && !st.ffmpeg_missing) {
      showDevice(key);
      osNotify(`dev:${key}`, t.ntSyncing(name), st.next_tracks > 0 ? t.ntConnect(count(st.next_tracks), bytesText(st.next_bytes)) : "");
      void startSyncFor(d);
      return;
    }
    // 「同期の内容を表示」：右半分に同期の内容を出す。
    showDevice(key);
    setPreviewKey(key);
    if (!notify) return;
    osNotify(`dev:${key}`, name, t.ntConnect(count(st.next_tracks), bytesText(st.next_bytes)), [{ id: "sync", label: t.sync }, { id: "open", label: t.ntOpen }]);
  };
  const onConnectedRef = useRef(onConnected);
  onConnectedRef.current = onConnected;

  // MTO Link：スマホで「今回は同期しない」のあとに「今すぐ同期」が押された。つながりが変わったら一覧を見直す。
  const aoaGoRef = useRef<(target: string) => void>(() => undefined);
  aoaGoRef.current = (target) => {
    const d = devices?.find((x) => x.info?.target === target && x.connected);
    if (!d?.settings) return;
    setSelected(deviceKey(d));
    void startSyncFor(d, false, false, true);
  };
  useEffect(() => {
    const go = api.onAoaGo((target) => aoaGoRef.current(target));
    const st = api.onAoaState(() => {
      void refreshDevices();
      lookCharging();
    });
    return () => {
      void go.then((u) => u());
      void st.then((u) => u());
    };
  }, [refreshDevices, lookCharging]);

  // 同期が終わったら、同期待ちの次の機器を始める（外れた機器は飛ばす）。
  useEffect(() => {
    if (!sync?.endedAt || syncQueue.length === 0) return;
    const [next, ...rest] = syncQueue;
    setSyncQueue(rest);
    const d = devices?.find((x) => deviceKey(x) === next && x.connected);
    if (d) void startSyncFor(d);
  }, [sync?.endedAt]); // eslint-disable-line react-hooks/exhaustive-deps

  // 同期が終わったら、アプリが前に出ていなければ Windows の通知でも知らせる。
  const notifiedEnd = useRef<number | null>(null);
  useEffect(() => {
    if (!sync || !sync.endedAt || notifiedEnd.current === sync.endedAt) return;
    notifiedEnd.current = sync.endedAt;
    const o = sync.outcome;
    const tag = `dev:${sync.deviceKey}`;
    if (o?.cancelled || o?.skipped) return void api.osNotifyHide(tag).catch(() => undefined);
    if (sync.error || o?.disconnected || (o && o.failed.length > 0)) {
      const why = sync.error ?? (o?.disconnected ? t.syncDisconnected : t.couldntSend(o!.failed.length));
      osNotify(tag, t.ntFailed(sync.deviceName), why, [{ id: "open", label: t.ntOpen }]);
    } else if (settings?.notify.sync_done !== false) {
      // 曲を送らなかった同期（プレイリストだけ・削除だけ）は「0曲を追加」と出さない。
      osNotify(tag, t.ntDone(sync.deviceName), sync.okCount > 0 ? t.ntAdded(count(sync.okCount)) : "");
    }
  }, [sync]); // eslint-disable-line react-hooks/exhaustive-deps

  // Windows の通知のボタンを押したとき。
  const toastRef = useRef<(e: { tag: string; action: string }) => void>(() => undefined);
  toastRef.current = ({ tag, action }) => {
    if (tag.startsWith("dev:")) {
      const key = tag.slice(4);
      const d = devices?.find((x) => deviceKey(x) === key);
      dismissPop(key);
      if (!d) return;
      setSelected(key);
      if (view.kind === "cd" || view.kind === "settings" || view.kind === "now") setView({ kind: "albums" });
      if (action === "sync") void startSyncFor(d, false, false, true);
    } else if (tag.startsWith("new:")) {
      const stable = tag.slice(4);
      const d = devices?.find((x) => x.info?.stable_id === stable);
      if (action === "ignore" && d) {
        void api.ignoreDevice(stable, deviceName(d)).then((s) => {
          setSettings(s);
          setRegistering(null);
          void refreshDevices();
        });
      } else if (d) setRegistering({ device: d, mode: "new" });
    } else if (tag === "cd") {
      setView({ kind: "cd" });
    }
  };
  useEffect(() => {
    const un = api.onToast((e) => toastRef.current(e));
    return () => void un.then((f) => f());
  }, []);

  const dismissPop = (key: string) => setPops((ps) => ps.filter((p) => p.key !== key));
  /** つないだ機器の欄を出す。CD の取り込み・設定・再生中の画面では機器の欄が隠れるので、ホームに戻る（取り込みは続く）。 */
  const showDevice = (key: string) => {
    if (syncRef.current && !syncRef.current.outcome && !syncRef.current.error && syncRef.current.deviceKey !== key) return;
    setSelected(key);
    const v = viewRef.current.kind;
    if (v === "cd" || v === "settings" || v === "now") setView({ kind: "albums" });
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
  // 右クリック：曲やアルバムなど、自分のメニューを持つ所はそれを出す（各所で preventDefault 済み）。
  // それ以外でブラウザのメニューを出さない。文字を打つ欄だけは、切り取り・コピー・貼り付けのメニューを出す。
  useEffect(() => {
    const onCtx = (e: MouseEvent) => {
      if (e.defaultPrevented) return;
      e.preventDefault();
      const el = e.target as HTMLElement;
      const field = el.closest<HTMLInputElement | HTMLTextAreaElement>("input:not([type=checkbox]):not([type=radio]):not([type=range]), textarea");
      if (!field || field.disabled) return;
      field.focus();
      const sel = (field.selectionEnd ?? 0) > (field.selectionStart ?? 0);
      const ro = field.readOnly;
      const run = (cmd: "cut" | "copy") => () => { document.execCommand(cmd); setMenu(null); };
      setMenu({
        x: e.clientX,
        y: e.clientY,
        items: [
          { icon: "content_cut", label: t.cut, kb: "Ctrl+X", disabled: !sel || ro, onClick: run("cut") },
          { icon: "content_copy", label: t.copy, kb: "Ctrl+C", disabled: !sel, onClick: run("copy") },
          {
            icon: "content_paste",
            label: t.paste,
            kb: "Ctrl+V",
            disabled: ro,
            onClick: () => {
              setMenu(null);
              void navigator.clipboard.readText().then((txt) => { field.focus(); document.execCommand("insertText", false, txt); }, console.error);
            },
          },
          "gap",
          { icon: "select_all", label: t.selectAll, kb: "Ctrl+A", onClick: () => { field.focus(); field.select(); setMenu(null); } },
        ],
      });
    };
    window.addEventListener("contextmenu", onCtx);
    return () => window.removeEventListener("contextmenu", onCtx);
  }, []);
  // 再生と次に再生。album を渡せばアルバムの曲順、ids なら渡した曲。「プレイリストに追加」は自分で作ったプレイリストを並べる。
  const playAnd = (p: Promise<PlayerView>) => void p.then(setPlayer).catch(console.error).finally(() => setMenu(null));
  const playItems = (album: string | null, ids: string[]): MenuItem[] => [
    {
      icon: "play_arrow",
      label: t.play,
      kb: "Enter",
      onClick: () => {
        setPlayFrom(album ? (library?.albums.find((a) => a.key === album)?.title ?? null) : null);
        playAnd(api.playerPlay(album, ids));
      },
    },
    { icon: "queue_play_next", label: t.playNext, onClick: () => playAnd(api.playerPlayNext(album, ids)) },
    {
      icon: "playlist_add",
      label: t.addToPlaylist,
      checks: playlistChecks(album, ids),
      subAction: { icon: "add", label: t.newPlaylistMenu, onClick: () => void newPlaylist(album, ids) },
    },
  ];
  const playlistMenu = (e: React.MouseEvent, p: PlaylistSummary) => {
    const playIds = async () => (await api.playlistTracks(p.id)).map((s) => s.id);
    setMenu({
      ...menuPoint(e),
      items: [
        { icon: "play_arrow", label: t.play, kb: "Enter", disabled: p.tracks === 0, onClick: () => void playIds().then((ids) => (setPlayFrom(p.name), playAnd(api.playerPlay(null, ids)))) },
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
        { icon: "info", label: t.albumInfoMenu, kb: "Alt+Enter", onClick: () => setPropsOf({ album: key, ids: [], title: album.title }) },
      ],
    });
  };
  // アルバムの「プレイリストに追加」ボタン。自分で作ったプレイリストを並べ、押すと入れる（入っていれば外す）。
  const playlistMenuFor = (e: React.MouseEvent, album: string) =>
    setMenu({
      ...menuPoint(e),
      items: [
        ...playlistChecks(album, []).map((c) => ({ icon: (c.checked ? "check" : "queue_music") as IconName, label: c.label, onClick: () => (c.onToggle(), setMenu(null)) })),
        ...(playlistChecks(album, []).length > 0 ? (["gap"] as MenuItem[]) : []),
        { icon: "add", label: t.newPlaylistMenu, onClick: () => (void newPlaylist(album, []), setMenu(null)) },
      ],
    });
  const trackMenu = (e: React.MouseEvent, id: string, title: string) =>
    setMenu({
      ...menuPoint(e),
      items: [
        ...playItems(null, [id]),
        "gap",
        { icon: "folder_open", label: t.showInExplorer, onClick: () => void api.reveal(null, [id]) },
        { icon: "info", label: t.songInfoMenu, kb: "Alt+Enter", onClick: () => setPropsOf({ album: null, ids: [id], title }) },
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
        { icon: "info", label: t.songInfoMenu, kb: "Alt+Enter", onClick: () => setPropsOf({ album: null, ids: [song.id], title: song.title }) },
      ],
    });
  };
  // 新しいプレイリスト：すぐに作って開き、名前を選んだ状態にする（NewPlaylistAdd・NewPlaylistMore の板）。
  // 名前はアルバムから作ったときはアルバム名、それ以外は「新しいプレイリスト」。
  const newPlaylist = async (album: string | null = null, ids: string[] = []) => {
    try {
      const detail = album ? await api.albumDetail(album) : null;
      const tracks = detail ? detail.tracks.map((x) => x.id) : ids;
      const name = album ? (library?.albums.find((a) => a.key === album)?.title ?? t.newPlaylistTitle) : t.newPlaylistTitle;
      const made = await api.playlistCreate(name, tracks);
      await loadPlaylists();
      setView({ kind: "playlist", id: made.id });
      setRenaming(made.id);
    } catch (e) {
      console.error(e);
    }
  };
  const renameDone = async (id: string, name: string | null) => {
    setRenaming(null);
    if (name === null) return;
    try {
      await api.playlistRename(id, name);
      await loadPlaylists();
    } catch (e) {
      console.error(e);
    }
  };
  const deletePlaylist = async () => {
    if (!deleteOf) return;
    setDeleting(true);
    try {
      await api.playlistDelete(deleteOf.id);
      if (view.kind === "playlist" && view.id === deleteOf.id) back();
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
        { icon: "sync", label: t.sync, disabled: !ready, onClick: () => { setSelected(key); void startSyncFor(d, false, false, true); } },
        { icon: "fact_check", label: t.reviewSync, disabled: !ready, onClick: () => { setSelected(key); setPreviewKey(key); if (view.kind === "cd" || view.kind === "settings") setView({ kind: "albums" }); } },
        "gap",
        { icon: "tune", label: t.deviceSettingsMenu, disabled: syncing, onClick: () => setRegistering({ device: d, mode: d.settings ? "edit" : "new" }) },
        ...(d.id && d.settings ? (["gap", { icon: "delete", label: t.removeDeviceMenu, disabled: syncing, onClick: () => setRemoveOf(d) }] as MenuItem[]) : []),
      ],
    });
  };

  const syncHere = sync && current && sync.deviceKey === deviceKey(current);
  // 機器の欄の上のタブ：つないでいる機器が2台以上のとき。
  const tabs = (devices ?? []).filter((d) => d.connected);
  const openAlbum = view.kind === "album" ? library?.albums.find((a) => a.key === view.key) : undefined;
  const openPlaylist = view.kind === "playlist" ? playlists?.find((p) => p.id === view.id) : undefined;
  // おすすめのまとめの曲（開いたときの並びのまま）。
  const mixSongs = useMemo(() => {
    if (view.kind !== "mix") return [];
    const byId = new Map((allSongs ?? []).map((s) => [s.id, s]));
    return view.ids.map((id) => byId.get(id)).filter((s): s is SongRow => !!s);
  }, [view, allSongs]);
  // CD の取り込みと設定では機器パネルを使わないので閉じる（ほかの画面に戻ると開く）。
  const panelWanted = !!current && view.kind !== "cd" && view.kind !== "settings" && view.kind !== "now";
  // 狭いときは重ねて出す。閉じると上のバーに機器の札が残る。
  // 増えた曲の確認は、機器の欄の代わりに右半分に出す。
  const reviewItems = newSongs?.albums.filter((a) => a.status === "review") ?? [];
  const reviewOpen = reviewAt !== null && reviewAt < reviewItems.length;
  const panelOpen = !reviewOpen && panelWanted && !(narrow && panelHidden);
  const overlay = (panelOpen || reviewOpen) && narrow;
  const closeReview = () => setReviewAt(null);
  const home = () => setView({ kind: "albums" });
  // 戻るボタンはどの画面でも同じ場所にあるので、1 回のつもりの押し（連打・ダブルクリック・マウスの戻るボタンの二重）で
  // 2 つ戻らないように、戻ってから動きが終わるまで（0.6 秒）は次の「戻る」を受けない。
  const lastBack = useRef(0);
  const back = () => {
    const now = performance.now();
    if (now - lastBack.current < 600) return;
    lastBack.current = now;
    const h = history.current.pop();
    restoreY.current = h ? h.y : null;
    setView(h?.v ?? { kind: "albums" }, "back");
  };
  const backRef = useRef(back);
  backRef.current = back;
  // Esc・Alt+←・マウスの戻るボタンで 1 つ戻る。ダイアログ・メニュー・重ねた機器の欄が開いているときは、そちらが先に閉じる。
  // 再生中の画面は自分で Esc を受ける。入力欄の中の Esc は入力欄のもの。
  useEffect(() => {
    const covered = () => !!document.querySelector('[aria-modal="true"], [role="menu"], .scrim');
    const onKey = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement | null)?.closest?.("input, textarea, select, [contenteditable='true']");
      const want = (e.key === "Escape" && !typing) || (e.altKey && e.key === "ArrowLeft") || e.key === "BrowserBack";
      if (!want || covered()) return;
      const k = viewRef.current.kind;
      if (k === "albums" || k === "now") return;
      e.preventDefault();
      backRef.current();
    };
    const onMouse = (e: MouseEvent) => {
      if (e.button !== 3 || covered() || viewRef.current.kind === "albums") return;
      e.preventDefault();
      backRef.current();
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mouseup", onMouse);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mouseup", onMouse);
    };
  }, []);
  // ホームでない画面には、左上に戻るボタンを置く。
  const withBack = (node: React.ReactNode, onBack: () => void = back) => (
    <div className="paged">
      <div className="backbar"><IconButton icon="arrow_back" label={t.back} onClick={onBack} /></div>
      {node}
    </div>
  );
  const playIds = (ids: string[], shuffle: boolean, from: string) => {
    if (ids.length === 0) return;
    setPlayFrom(from);
    const list = shuffle ? [...ids].sort(() => Math.random() - 0.5) : ids;
    void api.playerPlay(null, list).then(setPlayer).catch(console.error);
  };

  // 最低幅。機器の欄は狭いときは重ねて出すので、開いていても広げない。
  useEffect(() => {
    void currentWindow().setMinSize(new LogicalSize(MIN_WIDTH, MIN_HEIGHT)).catch(console.error);
  }, []);
  useEffect(() => {
    if (!overlay) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setPanelHidden(true);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [overlay]);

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
            albums={library?.albums ?? []}
            covers={covers}
            onOpenAlbum={(key) => setView({ kind: "album", key })}
            onOpen={(x) => setView({ kind: "album", key: x.album_key })}
            onPlay={(x) => void api.playerPlay(null, [x.id]).then(setPlayer).catch(console.error)}
            onMenu={(e, x) => trackMenu(e, x.id, x.title)}
            onOpenArtist={(name) => setView({ kind: "artist", name })}
          >
            <Field bare className="search" icon="search" value={query} placeholder={t.search} label={t.searchLabel} type="search" onChange={setQuery} />
          </SearchSongs>
        </div>
        <div className="end" data-tauri-drag-region>
          {charging.map((c) => (
            <button key={c.stable_id} type="button" className="chip" aria-expanded={chargingOpen === c.stable_id} onClick={() => setChargingOpen((o) => (o === c.stable_id ? null : c.stable_id))}>
              <Icon name="smartphone" />
              {c.name || t.phone}
              <Icon name="battery_charging_full" size={16} />
            </button>
          ))}
          {panelWanted && narrow && panelHidden && current && (
            <button type="button" className="chip on" onClick={() => setPanelHidden(false)}>
              <Icon name={current.settings ? kindIcon[current.settings.kind] : "devices"} />
              {deviceName(current)}
              {!!status?.next_tracks && <span className="tnum dim3">{t.chipAdds(count(status.next_tracks))}</span>}
            </button>
          )}
          {/* 開いている画面のボタン（下に印が付く）をもう一度押すと、その画面を閉じて来た画面へ戻る。 */}
          <IconButton icon="settings" label={t.settings} on={view.kind === "settings"} onClick={() => (view.kind === "settings" ? back() : setView({ kind: "settings" }))} />
          <WindowButtons />
        </div>
      </header>

      {chargingOpen && charging.some((c) => c.stable_id === chargingOpen) && (() => {
        const c = charging.find((x) => x.stable_id === chargingOpen)!;
        return (
          <div className="cpop" role="dialog" aria-label={c.name || t.phone}>
            <span className="t-cap">{t.chargingOnly}</span>
            <span className="nm2">{c.name || t.phone}</span>
            {c.link === "connecting" ? (
              <span className="t-sub why">{t.linkConnecting}</span>
            ) : c.link === "setup" ? (
              <>
                <span className="hd2">{t.usbSetup}</span>
                <span className="t-sub why">{t.usbSetupWhy}</span>
                <div className="bt">
                  <Button kind="primary" large disabled={usbBusy} onClick={async () => {
                    setUsbBusy(true);
                    try {
                      await api.aoaSetup();
                      await api.aoaRemember(c.serial, true);
                    } catch (e) {
                      window.alert(String(e));
                    } finally {
                      setUsbBusy(false);
                      lookCharging();
                    }
                  }}>{t.usbAllow}</Button>
                  <Button kind="text" onClick={() => setChargingOpen(null)}>{t.later}</Button>
                </div>
              </>
            ) : (
              <>
                <span className="t-sub why" title={c.error ?? undefined}>{t.linkWhy}</span>
                <div className="bt">
                  <Button kind="primary" large onClick={() => {
                    setChargingOpen(null);
                    setLinkFor(c);
                    // 入れたあとケーブルを挿し直したら、MTO Link とつなぐ。
                    void api.aoaRemember(c.serial, false);
                  }}>{t.linkGet}</Button>
                </div>
                <span className="t-sub why">{t.linkOr}</span>
              </>
            )}
            <Button kind="text" className="bare" onClick={async () => {
              setChargingOpen(null);
              setSettings(await api.ignoreDevice(c.stable_id, c.name || t.phone));
              setCharging((cs) => cs.filter((x) => x.stable_id !== c.stable_id));
            }}>{t.hideDevice}</Button>
          </div>
        );
      })()}

      {linkFor && <LinkDialog onClose={() => setLinkFor(null)} />}
      {linkMtp && (
        <LinkDialog
          onClose={() => setLinkMtp(null)}
          // 入れたあとケーブルを挿し直したら、MTO Link とつなぐ（Retro は MTP のままでも切り替える）。
          onPick={(app) => void api.aoaRememberMtp(linkMtp, app === "retro").catch(console.error)}
        />
      )}
      {pairing && <PairDialog pair={pairing} onCancel={() => { void api.aoaPairCancel(pairing.serial); setPairing(null); }} />}

      <div className={(panelOpen || reviewOpen) && !overlay ? "body with-panel" : "body"}>


        {view.kind === "now" && player?.id ? (
          <NowPlaying
            view={player}
            album={library?.albums.find((a) => a.key === player.album_key)}
            covers={covers}
            source={playFrom ?? library?.albums.find((a) => a.key === player.album_key)?.title ?? null}
            onChange={setPlayer}
            onClose={back}
            onOpenAlbum={(key) => setView({ kind: "album", key })}
            onOpenArtist={(name) => setView({ kind: "artist", name })}
            onTrackMenu={trackMenu}
            onAddToPlaylist={(e, id) => setMenu({ ...menuPoint(e), items: [playItems(null, [id])[2]] })}
            favorites={favorites}
            onFavorite={(id, on) => void api.setFavorite(id, on, t.favorite).then((ids) => { setFavorites(new Set(ids)); void loadPlaylists(); }, console.error)}
          />
        ) : view.kind === "artist" && library ? (
          <Artist
            name={view.name}
            albums={library.albums}
            songs={allSongs}
            covers={covers}
            onBack={back}
            onOpenAlbum={(key) => setView({ kind: "album", key })}
            onAlbumMenu={albumMenu}
            onTrackMenu={trackMenu}
            onMore={(e, ids) => setMenu({ ...menuPoint(e), items: playItems(null, ids) })}
            onPlayIds={playIds}
          />
        ) : view.kind === "playlists" ? (
          withBack(<Playlists
            lists={playlists}
            error={playlistError}
            covers={covers}
            onNewAuto={() => setAutoDialog({ edit: null })}
            onNew={() => void newPlaylist()}
            onOpen={(p) => (p.rule ? setAutoDialog({ edit: p }) : setView({ kind: "playlist", id: p.id }))}
            onMenu={playlistMenu}
          />)
        ) : view.kind === "list" ? (
          withBack(
            <main className="main home">
              <section className="row">
                <div className="rh"><h2 className="t-title">{view.title}</h2><span className="t-sub tnum">{t.allAlbumsSub(count(view.keys.length), count((library?.albums ?? []).filter((a) => view.keys.includes(a.key)).reduce((n, a) => n + a.tracks, 0)))}</span></div>
                <div className="grid">
                  {(library?.albums ?? []).filter((a) => view.keys.includes(a.key)).map((a) => (
                    <AlbumCard key={a.key} a={a} cover={covers[a.key]} onOpen={(key) => setView({ kind: "album", key })} onMenu={albumMenu} />
                  ))}
                </div>
              </section>
            </main>,
          )
        ) : view.kind === "mix" ? (
          <MixDetail
            onOpenArtist={(name) => setView({ kind: "artist", name })}
            title={view.title}
            songs={mixSongs}
            covers={covers}
            shuffle={view.shuffle}
            playingId={player?.id ?? null}
            onBack={back}
            onPlay={(i) => {
              setPlayFrom(view.title);
              void api.playerPlay(null, mixSongs.map((s) => s.id), i).then(setPlayer).catch(console.error);
            }}
            onShuffle={() => playIds(mixSongs.map((s) => s.id), true, view.title)}
            onMenu={trackMenu}
            onProps={(id, title) => setPropsOf({ album: null, ids: [id], title })}
          />
        ) : view.kind === "playlist" && openPlaylist ? (
          <PlaylistDetail
            playlist={openPlaylist}
            songs={playlistSongs[openPlaylist.id]}
            covers={covers}
            playingId={player?.id ?? null}
            onBack={back}
            onEdit={() => setEditOf({ p: openPlaylist, mode: "edit" })}
            renaming={renaming === openPlaylist.id}
            onRenameStart={() => setRenaming(openPlaylist.id)}
            onRenameDone={(name) => void renameDone(openPlaylist.id, name)}
            onDelete={() => setDeleteOf(openPlaylist)}
            onPlay={(i) => {
              setPlayFrom(openPlaylist.name);
              void api.playerPlay(null, (playlistSongs[openPlaylist.id] ?? []).map((s) => s.id), i).then(setPlayer).catch(console.error);
            }}
            onRemove={(i) => void removeAt(openPlaylist, i)}
            onMenu={(e, i) => playlistRowMenu(e, openPlaylist, i)}
            onOpenArtist={(name) => setView({ kind: "artist", name })}
            onProps={(i) => {
              const s = playlistSongs[openPlaylist.id]?.[i];
              if (s) setPropsOf({ album: null, ids: [s.id], title: s.title });
            }}
          />
        ) : view.kind === "settings" && settings ? (
          withBack(<SettingsPage
            settings={settings}
            start={view.start}
            devices={devices ?? []}
            onChange={setSettings}
            onChooseLibrary={chooseLibrary}
            onLibraryExtra={async (paths) => {
              setSettings(await api.setLibraryExtra(paths));
              await loadLibrary(true);
            }}
            onEditDevice={(d) => setRegistering({ device: d, mode: "edit" })}
          />)
        ) : view.kind === "cd" && cdDrive ? null : view.kind === "album" && openAlbum ? (
          <AlbumDetail
            album={openAlbum}
            onOpenArtist={(name) => setView({ kind: "artist", name })}
            cover={covers[openAlbum.key]}
            onBack={back}
            onShuffle={(ids) => playIds(ids, true, openAlbum.title)}
            onAddToPlaylist={(e) => playlistMenuFor(e, openAlbum.key)}
            onMenu={(e, id, title) => (id ? trackMenu(e, id, title) : albumMenu(e, openAlbum.key))}
            onProps={(id, title) => setPropsOf(id ? { album: null, ids: [id], title } : { album: openAlbum.key, ids: [], title })}
            onPlay={(i) => {
              setPlayFrom(openAlbum.title);
              void api.playerPlay(openAlbum.key, [], i).then(setPlayer).catch(console.error);
            }}
            playingId={player?.id ?? null}
          />
        ) : (library || libState !== "idle") && settings?.library ? (
          <Home
            library={library ?? { root: settings.library, songs: 0, albums: [], unreadable: 0 }}
            scan={libState === "loading" ? (scan ?? "start") : null}
            missing={libState === "error" ? { path: settings.library, error: libError ?? "" } : null}
            onRescan={() => void loadLibrary(true)}
            newSongs={newSongs && !newSongs.albums.some((a) => a.status === "pending") ? newSongs : null}
            onReviewNew={() => setReviewAt(0)}
            onCloseNew={() => {
              setNewSongs(null);
              setReviewAt(null);
              void api.dismissNewSongs();
            }}
            onChangeFolder={async () => {
              const dir = await openDialog({ directory: true, multiple: false });
              if (typeof dir === "string") void chooseLibrary(dir);
            }}
            songs={allSongs}
            playlists={playlists}
            covers={covers}
            cdDrive={cdDrive?.drive ?? null}
            sort={sort}
            onSort={setSort}
            onOpenAlbum={(key) => setView({ kind: "album", key })}
            onAlbumMenu={albumMenu}
            onPlayIds={playIds}
            onOpenMix={(title, ids, shuffle) => setView({ kind: "mix", title, ids, shuffle })}
            onImportCd={() => setView({ kind: "cd" })}
            cd={cdStatus}
            onCancelCd={() => cdCtl.current?.cancel()}
            onFinishCd={() => cdCtl.current?.finishBatch()}
            onOpenPlaylist={(p) => (p.rule ? setAutoDialog({ edit: p }) : setView({ kind: "playlist", id: p.id }))}
            onNewPlaylist={() => void newPlaylist()}
            onSeeAll={(title, keys) => setView({ kind: "list", title, keys })}
            onSeePlaylists={() => setView({ kind: "playlists" })}
          />
        ) : (
          <Library
            libState={libState}
            hasLibraryFolder={!!settings?.library}
            libraryPath={settings?.library ?? null}
            onChooseLibrary={chooseLibrary}
            onReload={() => void loadLibrary(true)}
          />
        )}

        {cdDrive && (view.kind === "cd" || cdStatus) && (
          <div style={{ display: view.kind === "cd" ? "contents" : "none" }}>
            {withBack(
              <CdImport
                drive={cdDrive.drive}
                product={cdDrive.name}
                hasLibrary={!!settings?.library}
                lookup={settings?.cd.lookup !== false}
                reimport={!!settings?.cd.reimport}
                onImported={() => void loadLibrary(true, true)}
                onReview={() => { home(); setReviewAt(0); }}
                onClose={home}
                onStatus={setCdStatus}
                onFinished={(f) => {
                  if (viewRef.current.kind === "cd") return;
                  const key = `cd-done-${Date.now()}`;
                  setPops((ps) => [...ps, { kind: "cd-done", key, ...f }]);
                }}
                ctl={cdCtl}
              />,
            )}
          </div>
        )}

        {reviewOpen && newSongs && (
          <>
            {overlay && <div className="scrim" onClick={closeReview} />}
            <section className={overlay ? "box ovl" : "box"} aria-label={t.reviewCap(reviewAt! + 1, reviewItems.length)}>
              <NewSongsReview
                root={newSongs.root}
                items={reviewItems}
                index={reviewAt!}
                cover={covers[reviewItems[reviewAt!].album_key]}
                onSkip={() => setReviewAt((i) => (i === null || i + 1 >= reviewItems.length ? null : i + 1))}
                onApplied={(v) => {
                  setNewSongs(v);
                  void api.loadLibrary(false).then(setLibrary, console.error);
                }}
                onClose={closeReview}
              />
            </section>
          </>
        )}

        {panelOpen && current && (
          <div
            style={{ display: "contents" }}
            onContextMenu={(e) => {
              e.preventDefault();
              deviceMenu(e, current);
            }}
          >
          {overlay && <div className="scrim" onClick={() => setPanelHidden(true)} />}
          <section className={overlay ? "box ovl" : "box"} aria-label={deviceName(current)}>
          {tabs.length > 1 && (
            <div className="tabs" role="tablist" aria-label={t.regionDevices}>
              {tabs.map((d) => {
                const k = deviceKey(d);
                const on = k === deviceKey(current);
                const running = sync && !sync.outcome && !sync.error ? sync : null;
                const st = running && running.deviceKey === k ? `${syncPct(running)} %` : syncQueue.includes(k) ? t.waitingSync : "";
                return (
                  <button key={k} type="button" role="tab" aria-selected={on} className={on ? "tab on" : "tab"} onClick={() => setSelected(k)}>
                    <Icon name={d.settings ? kindIcon[d.settings.kind] : "devices"} size={18} />
                    <span className="tn">{deviceName(d)}</span>
                    {st && <span className="ts tnum">{st}</span>}
                  </button>
                );
              })}
            </div>
          )}
          {syncHere && !sync.outcome && !sync.error && !syncWaiting(sync) ? (
            <SyncPanel sync={sync} device={current} covers={covers} onCancel={() => { setSync((s) => (s ? { ...s, canceling: true } : s)); void api.cancelSync(); }} />
          ) : (
            <DevicePanel
              device={current}
              status={status}
              statusError={statusError}
              busy={(syncing && !!syncHere) || syncQueue.includes(deviceKey(current))}
              albums={sortAlbums(library?.albums ?? [], sort)}
              playlists={playlists}
              covers={covers}
              state={
                syncQueue.includes(deviceKey(current))
                  ? t.waitingSync
                  : syncHere && (syncWaiting(sync) || sync.outcome?.skipped)
                    ? t.linkConnected
                    : syncHere
                      ? resultState(sync, current)
                      : undefined
              }
              result={
                !syncHere ? undefined : syncWaiting(sync) ? (
                  <WaitCard wait={sync.wait!} onGo={() => void api.aoaDecide(true)} onSkip={() => void api.aoaDecide(false)} />
                ) : sync.outcome?.skipped ? (
                  current.connected ? <WaitCard wait="skipped" onGo={() => void startSyncFor(current, false, false, true)} /> : undefined
                ) : syncCleanDone(sync) ? (
                  <DoneCard sync={sync} device={current} onClose={closeSync} />
                ) : (
                  <ResultCard
                    sync={sync}
                    device={current}
                    onClose={closeSync}
                    onResume={() => void startSync(false, true)}
                    onDecline={() => setSync((s) => (s?.outcome ? { ...s, outcome: { ...s.outcome, disconnected: false, cancelled: true } } : s))}
                    onChangeItems={() => setRegistering({ device: current, mode: "edit" })}
                  />
                )
              }
              onLocateFfmpeg={async () => {
                const f = await openDialog({ multiple: false, directory: false, filters: [{ name: "ffmpeg", extensions: ["exe"] }] });
                if (typeof f === "string") setSettings(await api.setFfmpeg(f));
              }}
              preview={previewKey === deviceKey(current) && !syncHere}
              onCancelPreview={() => setPreviewKey(null)}
              onSync={(...a) => {
                setPreviewKey(null);
                return startSync(...a);
              }}
              onEdit={() => setRegistering({ device: current, mode: current.settings ? "edit" : "new" })}
              onSettings={() => setView({ kind: "settings" })}
              onOpenAlbum={(key) => setView({ kind: "album", key })}
              onAlbumMenu={albumMenu}
              onSeeAll={(keys) => setView({ kind: "list", title: t.deviceAlbums(deviceName(current)), keys })}
              onAddAlbum={(key) => current.id && void toggleFor(current.id, key, true)}
              onAddAuto={(e) => addAutoMenu(e, current)}
              onAutoMenu={(e, p) => autoOnDeviceMenu(e, current, p)}
              onOpenAuto={(p) => setAutoDialog({ edit: p })}
              songs={allSongs}
              onAddSong={(song) => current.id && void setSongFor(current.id, song, true)}
              onRemoveAlbum={(key) => current.id && void toggleFor(current.id, key, false)}
              onRemoveSong={(song) => current.id && void setSongFor(current.id, song, false)}
              onRemoveAuto={(pid) => current.id && void setDeviceLists(current.id, (current.settings?.playlists ?? []).filter((x) => x !== pid))}
            />
          )}
          </section>
          </div>
        )}
      </div>

      {view.kind !== "now" && <PlayBar view={player} cover={player?.album_key ? covers[player.album_key] : null} upsample={settings?.playback?.upsample ?? null} onChange={setPlayer} onOpen={() => setView({ kind: "now" })} onUpsampling={() => setView({ kind: "settings", start: "playback" })} />}

      <Pops
        pops={cdStatus && view.kind !== "cd" && view.kind !== "albums" && !cdPopHidden ? [...pops, { kind: "cd", key: "cd" }] : pops}
        cd={cdStatus}
        onOpenCd={() => setView({ kind: "cd" })}
        onCancelCd={() => cdCtl.current?.cancel()}
        onFinishCd={() => cdCtl.current?.finishBatch()}
        onReviewCd={() => setReviewAt(0)}
        onDismiss={(key) => (key === "cd" ? setCdPopHidden(true) : dismissPop(key))}
      />

      {menu && <ContextMenu menu={menu} onClose={closeMenu} />}

      {autoDialog && (
        <AutoPlaylistDialog
          edit={autoDialog.edit}
          covers={covers}
          onClose={() => setAutoDialog(null)}
          onSaved={(p) => {
            const dev = autoDialog.forDevice;
            setAutoDialog(null);
            if (dev && p) void setDeviceLists(dev, [...(settings?.devices[dev]?.playlists ?? []), p.id]);
            void loadPlaylists();
          }}
        />
      )}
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
          onSaved={(moved) => {
            const old = propsOf.album;
            void loadLibrary(true).then(async (ok) => {
              // 照合でアルバムの名前が変わったら、開いているアルバムの画面を新しいアルバムに付け替える。
              if (!ok || !moved || !old) return;
              const a = (await api.loadLibrary(false)).albums.find((x) => x.title === moved.title && x.artist === moved.artist);
              const v = viewRef.current;
              if (a && v.kind === "album" && v.key === old) setView({ kind: "album", key: a.key }, "replace");
            });
          }}
        />
      )}

      {registering && (
        <RegisterDialog
          device={registering.device}
          mode={registering.mode}
          onClose={() => setRegistering(null)}
          onGetLink={(target) => {
            setRegistering(null);
            setLinkMtp(target);
          }}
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

/** メディアクエリに合っているか。変わると描き直す。 */
function useMedia(q: string): boolean {
  const [on, setOn] = useState(() => window.matchMedia(q).matches);
  useEffect(() => {
    const m = window.matchMedia(q);
    const f = () => setOn(m.matches);
    m.addEventListener("change", f);
    return () => m.removeEventListener("change", f);
  }, [q]);
  return on;
}
