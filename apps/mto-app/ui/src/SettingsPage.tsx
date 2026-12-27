// 設定の画面。左に大きな「設定」と項目の一覧、右に項目ごとの面。デザイン案の NewSettings / NewAbout の板と同じ。
import capitataLogo from "./capitata.svg";
import { useEffect, useRef, useState } from "react";
import { openDialog } from "./host";
import { api, type CacheSettings, type CdSettings, type DeviceView, type FfmpegInfo, type RipFormat, type Settings } from "./api";
import { bytesText } from "./format";
import { langPref, motionPref, reducedMotion, setLangPref, setMotionPref, type LangPref, type MotionPref } from "./prefs";
import { Button, Check, Field, Icon, Select, Seg, Switch } from "./ui";
import { kindIcon, t } from "./text";

export type Tab = "library" | "cd" | "playback" | "sync" | "devices" | "display" | "about";

const CACHE_MIN_GB = 1;
const CACHE_MAX_GB = 100;
/** CD の連続取り込み（取り込みの画面のスイッチと同じ）。 */
const CONT_KEY = "mto.cdContinuous";

/** `ffmpeg version 7.1.1-essentials_build-…` から `7.1.1` を取り出す。 */
function ffmpegVersion(line: string): string {
  const m = line.match(/version\s+n?([0-9][0-9.]*)/i);
  return m ? m[1].replace(/\.$/, "") : line;
}

/** 設定された CDDB サーバーの URL からホスト名を取り出す（送信先の表示用）。 */
function cddbHost(url: string | null | undefined): string | null {
  if (!url) return null;
  try {
    return new URL(url).hostname || null;
  } catch {
    return null;
  }
}

function ReadField({ text }: { text: string }) {
  return (
    <span className="c-field field" title={text}>
      <span className="ellipsis" style={{ flex: 1, minWidth: 0 }}>{text}</span>
    </span>
  );
}

/** 変換したファイルを取っておく量の上限。動かしている間は保存せず、止めてから少し待って保存する。 */
function CacheSlider({ value, onChange }: { value: number; onChange: (gb: number) => void }) {
  const [v, setV] = useState(value);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => setV(value), [value]);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const p = ((v - CACHE_MIN_GB) / (CACHE_MAX_GB - CACHE_MIN_GB)) * 100;
  const text = `${v} GB`;
  return (
    <div className="c-slider" style={{ width: 424 }}>
      <span className="dim" style={{ minWidth: "5em" }}>{t.cacheMax}</span>
      <span className="rail">
        <span className="fill" style={{ width: `${p}%` }} />
        <span className="knob" style={{ left: `${p}%` }} />
        <input
          type="range"
          min={CACHE_MIN_GB}
          max={CACHE_MAX_GB}
          step={1}
          value={v}
          aria-label={t.cacheMax}
          aria-valuetext={text}
          onChange={(e) => {
            const n = Number(e.target.value);
            setV(n);
            window.clearTimeout(timer.current);
            timer.current = window.setTimeout(() => onChange(n), 600);
          }}
        />
      </span>
      <span className="val">{text}</span>
    </div>
  );
}

function Row({ label, sub, children }: { label: string; sub?: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className="row">
      <span className="rl">
        <span className="rt">{label}</span>
        {sub && <span className="rd">{sub}</span>}
      </span>
      {children}
    </div>
  );
}

export function SettingsPage(props: {
  settings: Settings;
  devices: DeviceView[];
  onChange: (s: Settings) => void;
  onChooseLibrary: (path: string) => void;
  /** 開いたときに見せる項目。 */
  start?: Tab;
  onLibraryExtra: (paths: string[]) => void;
  onEditDevice: (d: DeviceView) => void;
}) {
  const { settings } = props;
  const [tab, setTab] = useState<Tab>("library");
  const [ffmpeg, setFfmpeg] = useState<FfmpegInfo | null>(null);
  const [ffmpegError, setFfmpegError] = useState<string | null>(null);
  const [version, setVersion] = useState("");
  const [cacheBytes, setCacheBytes] = useState<number | null>(null);
  const [lang] = useState<LangPref>(langPref);
  const [motion, setMotion] = useState<MotionPref>(motionPref);
  const [continuous, setContinuous] = useState(() => localStorage.getItem(CONT_KEY) === "1");
  const [cddbDraft, setCddbDraft] = useState(settings.cd.cddb_url ?? "");
  const [cddbError, setCddbError] = useState<string | null>(null);
  useEffect(() => {
    setCddbDraft(settings.cd.cddb_url ?? "");
    setCddbError(null);
  }, [settings.cd.cddb_url]);
  const refs = useRef<Partial<Record<Tab, HTMLElement | null>>>({});
  const col = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setFfmpeg(null);
    setFfmpegError(null);
    api.ffmpegInfo().then(setFfmpeg, (e) => setFfmpegError(String(e)));
  }, [settings.ffmpeg]);
  useEffect(() => {
    api.appVersion().then(setVersion, () => setVersion(""));
  }, []);
  const refreshCache = () => void api.cacheSize().then(setCacheBytes, () => setCacheBytes(null));
  useEffect(refreshCache, [settings.cache.enabled, settings.cache.max_gb]);

  // 右の欄を読み進めると、左の一覧の今いる項目も替わる。
  useEffect(() => {
    const root = col.current;
    if (!root) return;
    const onScroll = () => {
      const top = root.getBoundingClientRect().top + 48;
      let cur: Tab = "library";
      for (const [k, el] of Object.entries(refs.current) as [Tab, HTMLElement | null][]) {
        if (el && el.getBoundingClientRect().top <= top) cur = k;
      }
      if (root.scrollTop + root.clientHeight >= root.scrollHeight - 4) cur = "about";
      setTab(cur);
    };
    root.addEventListener("scroll", onScroll, { passive: true });
    return () => root.removeEventListener("scroll", onScroll);
  }, []);

  const go = (v: Tab) => {
    setTab(v);
    refs.current[v]?.scrollIntoView({ behavior: reducedMotion() ? "auto" : "smooth", block: "start" });
  };
  useEffect(() => {
    if (props.start) {
      setTab(props.start);
      refs.current[props.start]?.scrollIntoView({ block: "start" });
    }
  }, [props.start]);
  const registered = props.devices.filter((d) => d.settings && d.id);
  const cd = settings.cd;
  const setCd = async (c: Partial<CdSettings>) => props.onChange(await api.setCdSettings({ ...cd, ...c }));
  const cddbSaved = cd.cddb_url ?? "";
  const cddbDirty = cddbDraft.trim() !== cddbSaved;
  const saveCddbUrl = async (raw: string) => {
    setCddbError(null);
    try {
      await setCd({ cddb_url: raw.trim() || null });
    } catch (e) {
      setCddbError(String(e));
    }
  };
  const extraHost = cddbHost(cd.cddb_url);
  const lookupSub = extraHost ? t.cdLookupSubCddb(extraHost) : t.cdLookupSub;
  const setCache = async (c: Partial<CacheSettings>) => props.onChange(await api.setCache({ ...settings.cache, ...c }));
  const scan = settings.scan ?? { on_start: true, lookup_new: true };
  const setScan = async (n: Partial<NonNullable<Settings["scan"]>>) => props.onChange(await api.setScan({ ...scan, ...n }));
  const playback = settings.playback ?? { upsample: null, best_quality: false, exclusive: false };
  const setPlayback = async (n: Partial<NonNullable<Settings["playback"]>>) => props.onChange(await api.setPlayback({ ...playback, ...n }));
  const bg = settings.background ?? { close_to_tray: true, start_at_login: false };
  const setBg = async (n: Partial<NonNullable<Settings["background"]>>) => props.onChange(await api.setBackground({ ...bg, ...n }));
  const setNotify = async (n: Partial<Settings["notify"]>) => props.onChange(await api.setNotify({ ...settings.notify, ...n }));
  const cdDir = cd.dir ?? settings.library;
  const cdExample = `${cdDir ? `${cdDir.replace(/[\\/]+$/, "")}\\` : ""}Hikari\\夜明けの手前\\01 はじまりの音.${cd.format}`;
  const tabs: [Tab, string][] = [
    ["library", t.tabLibrary],
    ["cd", t.tabCd],
    ["playback", t.tabPlayback],
    ["sync", t.tabSync],
    ["devices", t.tabDevices],
    ["display", t.tabDisplay],
    ["about", t.tabAbout],
  ];
  const section = (k: Tab, children: React.ReactNode) => (
    <section className="sc" aria-label={tabs.find((x) => x[0] === k)![1]} ref={(e) => void (refs.current[k] = e)}>
      <h2>{tabs.find((x) => x[0] === k)![1]}</h2>
      {children}
    </section>
  );

  return (
    <div className="stp">
      <nav className="idx" aria-label={t.settingsSections}>
        <h1 className="big">{t.settings}</h1>
        {tabs.map(([k, label]) => (
          <button key={k} type="button" className={tab === k ? "on" : undefined} aria-current={tab === k} onClick={() => go(k)}>
            {label}
          </button>
        ))}
      </nav>

      <div className="scol" ref={col}>
        {section(
          "library",
          <>
          <Row label={t.libraryFolder}>
            <span className="v16" style={{ gap: 8 }}>
            <span className="h8">
              <ReadField text={settings.library ?? "—"} />
              <Button
                className="w1"
                onClick={async () => {
                  const dir = await openDialog({ directory: true, multiple: false });
                  if (typeof dir === "string") props.onChooseLibrary(dir);
                }}
              >
                {settings.library ? t.change : t.chooseFolder}
              </Button>
            </span>
            {(settings.library_extra ?? []).map((x) => (
              <span key={x} className="h8">
                <ReadField text={x} />
                <button type="button" className="c-btn icon dim2" aria-label={t.removeFolder(x)} title={t.removeFolder(x)} onClick={() => props.onLibraryExtra((settings.library_extra ?? []).filter((y) => y !== x))}>
                  <Icon name="close" />
                </button>
              </span>
            ))}
            {settings.library && (
              <span>
                <Button
                  kind="text"
                  className="bare"
                  onClick={async () => {
                    const dir = await openDialog({ directory: true, multiple: false });
                    if (typeof dir === "string") props.onLibraryExtra([...(settings.library_extra ?? []), dir]);
                  }}
                >
                  {t.addFolder}
                </Button>
              </span>
            )}
            </span>
          </Row>
          <Row label={t.rescanOnStart}>
            <Switch checked={scan.on_start} label={t.rescanOnStart} stateText={[t.on, t.off]} onChange={(on_start) => void setScan({ on_start })} />
          </Row>
          <Row label={t.lookupNew} sub={lookupSub}>
            <Switch checked={scan.lookup_new} label={t.lookupNew} stateText={[t.on, t.off]} onChange={(lookup_new) => void setScan({ lookup_new })} />
          </Row>
          </>,
        )}

        {section(
          "cd",
          <>
            <Row label={t.saveTo}>
              <span className="h8">
                <ReadField text={cdDir ?? "—"} />
                <Button
                  className="w1"
                  onClick={async () => {
                    const dir = await openDialog({ directory: true, multiple: false });
                    if (typeof dir === "string") void setCd({ dir: dir === settings.library ? null : dir });
                  }}
                >
                  {t.change}
                </Button>
              </span>
            </Row>
            <Row label={t.cdFormat}>
              <Seg<RipFormat> value={cd.format} label={t.cdFormat} onChange={(format) => void setCd({ format })} options={[["flac", "FLAC"], ["wav", "WAV"]]} />
            </Row>
            <Row label={t.continuousImport}>
              <Switch
                checked={continuous}
                label={t.continuousImport}
                stateText={[t.on, t.off]}
                onChange={(v) => {
                  localStorage.setItem(CONT_KEY, v ? "1" : "0");
                  setContinuous(v);
                }}
              />
            </Row>
            <Row label={t.alreadyCds}>
              <Seg<"skip" | "again"> value={cd.reimport ? "again" : "skip"} label={t.alreadyCds} onChange={(v) => void setCd({ reimport: v === "again" })} options={[["skip", t.skipCd], ["again", t.importAgain]]} />
            </Row>
            <Row label={t.cdLookup} sub={lookupSub}>
              <span className="v16" style={{ gap: 0 }}>
                <Check checked={cd.lookup} onChange={(lookup) => void setCd({ lookup })}>{t.cdLookupNames}</Check>
                <Check checked={cd.covers} onChange={(covers) => void setCd({ covers })}>{t.cdLookupCovers}</Check>
              </span>
            </Row>
            <Row label={t.cdCddb} sub={t.cdCddbSub}>
              <span className="v16" style={{ gap: 6 }}>
                <span className="h8">
                  <Field
                    width="w2"
                    value={cddbDraft}
                    label={t.cdCddb}
                    placeholder={t.off}
                    error={!!cddbError}
                    onEnter={() => void saveCddbUrl(cddbDraft)}
                    onChange={(v) => {
                      setCddbDraft(v);
                      setCddbError(null);
                    }}
                  />
                  {cddbDirty && <Button className="w1" onClick={() => void saveCddbUrl(cddbDraft)}>{t.save}</Button>}
                  {!cddbDirty && !!cd.cddb_url && <Button className="w1" onClick={() => void saveCddbUrl("")}>{t.off}</Button>}
                </span>
                {cddbError && <span className="rd err">{cddbError}</span>}
                <span>
                  <Button kind="text" className="bare" onClick={() => void api.openDoc("cddb")}>{t.cdCddbGuide}</Button>
                </span>
              </span>
            </Row>
            <Row label={t.cdFileNames}>
              <span className="v16" style={{ gap: 6 }}>
                <ReadField text={t.cdFileNamePattern(cd.format)} />
                <span className="rd">{t.layoutExample(cdExample)}</span>
              </span>
            </Row>
          </>,
        )}

        {section(
          "playback",
          <>
            <Row label={t.upsampling}>
              <Select
                value={String(playback.upsample ?? 0)}
                options={[["0", t.off], ["48000", "48 kHz"], ["96000", "96 kHz"], ["192000", "192 kHz"]]}
                label={t.upsampling}
                onChange={(v) => void setPlayback({ upsample: v === "0" ? null : Number(v) })}
              />
            </Row>
            <Row label={t.convQuality}>
              <Seg value={playback.best_quality ? "best" : "std"} options={[["std", t.qualityStandard], ["best", t.qualityBest]]} label={t.convQuality} onChange={(v) => void setPlayback({ best_quality: v === "best" })} />
            </Row>
            <Row label={t.exclusiveMode} sub={t.exclusiveSub}>
              <Switch checked={playback.exclusive} label={t.exclusiveMode} stateText={[t.on, t.off]} onChange={(exclusive) => void setPlayback({ exclusive })} />
            </Row>
          </>,
        )}

        {section(
          "sync",
          <>
            <Row label={t.keepInTray}>
              <Switch checked={bg.close_to_tray} label={t.keepInTray} stateText={[t.on, t.off]} onChange={(close_to_tray) => void setBg({ close_to_tray })} />
            </Row>
            <Row label={t.startAtLogin}>
              <Switch checked={bg.start_at_login} label={t.startAtLogin} stateText={[t.on, t.off]} onChange={(start_at_login) => void setBg({ start_at_login })} />
            </Row>
            <Row label={t.ffmpegLocation}>
              <span className="v16" style={{ gap: 6 }}>
                <span className="h8">
                  <ReadField text={settings.ffmpeg ?? ffmpeg?.path ?? t.ffmpegAuto} />
                  <Button
                    className="w1"
                    onClick={async () => {
                      const f = await openDialog({ multiple: false, directory: false, filters: [{ name: "ffmpeg", extensions: ["exe"] }] });
                      if (typeof f === "string") props.onChange(await api.setFfmpeg(f));
                    }}
                  >
                    {t.change}
                  </Button>
                </span>
                {ffmpeg && <span className="rd tnum">{t.ffmpegFound(ffmpegVersion(ffmpeg.version), ffmpeg.is_gpl ? "GPL" : "LGPL")}</span>}
                {ffmpegError && (
                  <span className="rd h8" style={{ gap: 6 }}>
                    <span className="err"><Icon name="error" size={16} /></span>
                    {t.noFfmpeg}
                  </span>
                )}
                {settings.ffmpeg && (
                  <span>
                    <Button kind="text" className="back" onClick={async () => props.onChange(await api.setFfmpeg(null))}>{t.ffmpegAuto}</Button>
                  </span>
                )}
              </span>
            </Row>
            <Row label={t.cacheRow}>
              <span className="v16" style={{ gap: 6 }}>
                <Switch checked={settings.cache.enabled} label={t.cacheRow} stateText={[t.on, t.off]} onChange={(enabled) => void setCache({ enabled })} />
                {settings.cache.enabled && <CacheSlider value={settings.cache.max_gb} onChange={(max_gb) => void setCache({ max_gb })} />}
                {cacheBytes !== null && cacheBytes > 0 && (
                  <span>
                    <Button onClick={async () => { await api.cacheClear(); refreshCache(); }}>{t.cacheClear(bytesText(cacheBytes))}</Button>
                  </span>
                )}
              </span>
            </Row>
          </>,
        )}

        {section(
          "devices",
          <>
            <Row label={t.yourDevices}>
              <span className="v16" style={{ gap: 8 }}>
                {registered.length === 0 && <span className="t-sub mute" style={{ lineHeight: "32px" }}>{t.noneYet}</span>}
                {registered.map((d) => (
                  <span key={d.id} className="dl">
                    <span className="c-field">
                      <Icon name={kindIcon[d.settings!.kind]} size={20} />
                      <span className="ellipsis">{d.settings!.name}</span>
                    </span>
                    <Button className="w1" onClick={() => props.onEditDevice(d)}>{t.deviceSettingsOpen}</Button>
                  </span>
                ))}
              </span>
            </Row>
            <Row label={t.ignoredDevices}>
              <span className="v16" style={{ gap: 8 }}>
                {settings.ignored.length === 0 && <span className="t-sub mute" style={{ lineHeight: "32px" }}>{t.noneYet}</span>}
                {settings.ignored.map((id) => (
                  <span key={id} className="dl">
                    <span className="c-field"><span className="ellipsis">{settings.ignored_names?.[id] ?? id}</span></span>
                    <Button className="w1" onClick={async () => props.onChange(await api.unignoreDevice(id))}>{t.restore}</Button>
                  </span>
                ))}
              </span>
            </Row>
          </>,
        )}

        {section(
          "display",
          <>
            <Row label={t.notifyRow}>
              <span className="v16" style={{ gap: 0 }}>
                <Check checked={settings.notify.connect} onChange={(connect) => void setNotify({ connect })}>{t.notifyConnect}</Check>
                <Check checked={settings.notify.sync_done} onChange={(sync_done) => void setNotify({ sync_done })}>{t.notifySyncDone}</Check>
              </span>
            </Row>
            <Row label={t.language}>
              <Seg<LangPref> value={lang} label={t.language} onChange={setLangPref} options={[["ja", "日本語"], ["en", "English"], ["system", t.useWindows]]} />
            </Row>
            <Row label={t.motion}>
              <Seg<MotionPref>
                value={motion}
                label={t.motion}
                onChange={(m) => {
                  setMotionPref(m);
                  setMotion(m);
                }}
                options={[["system", t.useWindows], ["full", t.motionFull], ["reduced", t.motionReduced]]}
              />
            </Row>
          </>,
        )}

        {section(
          "about",
          <>
            <div className="cap">
              <img src={capitataLogo} alt="Capitata" />
              <span className="t-sub">{t.madeBy}</span>
            </div>
            <Row label={t.website}>
              <span><Button className="w1" onClick={() => void api.openDoc("capitata")}>capitata.dev</Button></span>
            </Row>
            <Row label={t.appName}>
              <span className="t-sub tnum val">{version}</span>
            </Row>
            <Row label={t.sourceCode}>
              <span><Button className="w1" onClick={() => void api.openDoc("github")}>{t.openGithub}</Button></span>
            </Row>
            <Row label={t.docThirdParty} sub={t.ossSub}>
              <span><Button className="w1" onClick={() => void api.openDoc("third-party")}>{t.licenses}</Button></span>
            </Row>
            <Row label={t.sentToRow} sub={t.sentToSub}>
              <span className="t-sub val">{extraHost ? t.sentToCddb(extraHost) : t.sentToValue}</span>
            </Row>
          </>,
        )}
        <div className="send" aria-hidden="true" />
      </div>
    </div>
  );
}
