// 設定の画面（中央の欄）。ライブラリ / CD の取り込み / 同期と変換 / 機器 / 表示と言語 / このアプリについて。
// 再生（アップサンプリング・排他モード）は、再生の出力を作り直す段階で足す。
import { useEffect, useRef, useState } from "react";
import { openDialog } from "./host";
import { api, type CacheSettings, type CdSettings, type DeviceView, type FfmpegInfo, type RipFormat, type Settings } from "./api";
import { bytesText } from "./format";
import { langPref, motionPref, reducedMotion, setLangPref, setMotionPref, type LangPref, type MotionPref } from "./prefs";
import { Button, Check, Icon, Seg, Switch } from "./ui";
import { kindIcon, t } from "./text";

type Tab = "library" | "cd" | "sync" | "devices" | "display" | "about";

const CACHE_MIN_GB = 1;
const CACHE_MAX_GB = 100;

/** `ffmpeg version 7.1.1-essentials_build-…` から `7.1.1` を取り出す。 */
function ffmpegVersion(line: string): string {
  const m = line.match(/version\s+n?([0-9][0-9.]*)/i);
  return m ? m[1].replace(/\.$/, "") : line;
}

function ReadField({ text, icon }: { text: string; icon?: "folder" }) {
  return (
    <span className="c-field w3" title={text}>
      {icon && <Icon name={icon} size={20} />}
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
    <div className="c-slider" style={{ width: 420 }}>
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

export function SettingsPage(props: {
  settings: Settings;
  devices: DeviceView[];
  onChange: (s: Settings) => void;
  onChooseLibrary: (path: string) => void;
  onEditDevice: (d: DeviceView) => void;
  onTour: () => void;
}) {
  const { settings } = props;
  const [tab, setTab] = useState<Tab>("library");
  const [ffmpeg, setFfmpeg] = useState<FfmpegInfo | null>(null);
  const [ffmpegError, setFfmpegError] = useState<string | null>(null);
  const [version, setVersion] = useState("");
  const [cacheBytes, setCacheBytes] = useState<number | null>(null);
  const [lang] = useState<LangPref>(langPref);
  const [motion, setMotion] = useState<MotionPref>(motionPref);
  const refs = useRef<Partial<Record<Tab, HTMLElement | null>>>({});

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

  const go = (v: Tab) => {
    setTab(v);
    refs.current[v]?.scrollIntoView({ behavior: reducedMotion() ? "auto" : "smooth", block: "start" });
  };
  const registered = props.devices.filter((d) => d.settings && d.id);
  const cd = settings.cd;
  const setCd = async (c: Partial<CdSettings>) => props.onChange(await api.setCdSettings({ ...cd, ...c }));
  const setCache = async (c: Partial<CacheSettings>) => props.onChange(await api.setCache({ ...settings.cache, ...c }));
  const setNotify = async (n: Partial<Settings["notify"]>) => props.onChange(await api.setNotify({ ...settings.notify, ...n }));
  const cdDir = cd.dir ?? settings.library;
  const cdExample = `${cdDir ? `${cdDir.replace(/[\\/]+$/, "")}\\` : ""}Hikari\\夜明けの手前\\01 はじまりの音.${cd.format}`;
  const cap = (k: Tab, text: string, first = false) => (
    <span className="t-cap" ref={(e) => void (refs.current[k] = e)} style={{ margin: first ? "0 0 4px" : "28px 0 4px" }}>{text}</span>
  );

  return (
    <main className="main">
      <div className="h8" style={{ justifyContent: "space-between", gap: 16, height: 32 }}>
        <h1 className="t-title">{t.settings}</h1>
        <Seg<Tab>
          value={tab}
          label={t.settingsSections}
          onChange={go}
          options={[
            ["library", t.tabLibrary],
            ["cd", t.tabCd],
            ["sync", t.tabSync],
            ["devices", t.tabDevices],
            ["display", t.tabDisplay],
            ["about", t.tabAbout],
          ]}
        />
      </div>

      <div style={{ display: "flex", flexDirection: "column" }}>
        {cap("library", "LIBRARY", true)}
        <div className="srow">
          <span className="rl"><span className="rt">{t.libraryFolder}</span></span>
          <span className="h8">
            <ReadField icon="folder" text={settings.library ?? "—"} />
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
        </div>

        {cap("cd", "CD IMPORT")}
        <div className="srow">
          <span className="rl"><span className="rt">{t.saveTo}</span></span>
          <span className="h8">
            <ReadField icon="folder" text={cdDir ?? "—"} />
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
        </div>
        <div className="srow">
          <span className="rl"><span className="rt">{t.cdFormat}</span></span>
          <Seg<RipFormat> value={cd.format} label={t.cdFormat} onChange={(format) => void setCd({ format })} options={[["flac", "FLAC"], ["wav", "WAV"]]} />
        </div>
        <div className="srow">
          <span className="rl">
            <span className="rt">{t.cdLookup}</span>
            <span className="rd">{t.cdLookupSub}</span>
          </span>
          <span className="v16" style={{ gap: 0 }}>
            <Check checked={cd.lookup} onChange={(lookup) => void setCd({ lookup })}>{t.cdLookupNames}</Check>
            <Check checked={cd.covers} onChange={(covers) => void setCd({ covers })}>{t.cdLookupCovers}</Check>
          </span>
        </div>
        <div className="srow">
          <span className="rl"><span className="rt">{t.cdFileNames}</span></span>
          <span className="v16" style={{ gap: 6 }}>
            <ReadField text={t.cdFileNamePattern(cd.format)} />
            <span className="rd">{t.layoutExample(cdExample)}</span>
          </span>
        </div>

        {cap("sync", "SYNC & CONVERSION")}
        <div className="srow">
          <span className="rl">
            <span className="rt">{t.ffmpegLocation}</span>
            <span className="rd">{t.ffmpegSub}</span>
          </span>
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
        </div>
        <div className="srow">
          <span className="rl">
            <span className="rt">{t.cacheRow}</span>
            <span className="rd">{t.cacheSub}</span>
          </span>
          <span className="v16" style={{ gap: 6 }}>
            <Switch checked={settings.cache.enabled} label={t.cacheRow} stateText={[t.on, t.off]} onChange={(enabled) => void setCache({ enabled })} />
            {settings.cache.enabled && <CacheSlider value={settings.cache.max_gb} onChange={(max_gb) => void setCache({ max_gb })} />}
            {cacheBytes !== null && cacheBytes > 0 && (
              <span>
                <Button onClick={async () => { await api.cacheClear(); refreshCache(); }}>{t.cacheClear(bytesText(cacheBytes))}</Button>
              </span>
            )}
          </span>
        </div>

        {cap("devices", "DEVICES")}
        <div className="srow">
          <span className="rl"><span className="rt">{t.yourDevices}</span></span>
          <span className="v16" style={{ gap: 8 }}>
            {registered.length === 0 && <span className="t-sub mute" style={{ lineHeight: "32px" }}>{t.noneYet}</span>}
            {registered.map((d) => (
              <span key={d.id} className="h8">
                <span className="c-field w3">
                  <Icon name={kindIcon[d.settings!.kind]} size={20} />
                  <span className="ellipsis">{d.settings!.name}</span>
                </span>
                <Button className="w1" onClick={() => props.onEditDevice(d)}>{t.deviceSettingsOpen}</Button>
              </span>
            ))}
          </span>
        </div>
        <div className="srow">
          <span className="rl">
            <span className="rt">{t.ignoredDevices}</span>
            <span className="rd">{t.ignoredSub}</span>
          </span>
          <span className="v16" style={{ gap: 8 }}>
            {settings.ignored.length === 0 && <span className="t-sub mute" style={{ lineHeight: "32px" }}>{t.noneYet}</span>}
            {settings.ignored.map((id) => (
              <span key={id} className="h8">
                <ReadField text={settings.ignored_names?.[id] ?? id} />
                <Button className="w1" onClick={async () => props.onChange(await api.unignoreDevice(id))}>{t.restore}</Button>
              </span>
            ))}
          </span>
        </div>
        <div className="srow">
          <span className="rl"><span className="rt">{t.notifyRow}</span></span>
          <span className="v16" style={{ gap: 0 }}>
            <Check checked={settings.notify.connect} onChange={(connect) => void setNotify({ connect })}>{t.notifyConnect}</Check>
            <Check checked={settings.notify.sync_done} onChange={(sync_done) => void setNotify({ sync_done })}>{t.notifySyncDone}</Check>
          </span>
        </div>

        {cap("display", "DISPLAY & LANGUAGE")}
        <div className="srow">
          <span className="rl"><span className="rt">{t.language}</span></span>
          <Seg<LangPref> value={lang} label={t.language} onChange={setLangPref} options={[["ja", "日本語"], ["en", "English"], ["system", t.useWindows]]} />
        </div>
        <div className="srow">
          <span className="rl">
            <span className="rt">{t.motion}</span>
            <span className="rd">{t.motionSub}</span>
          </span>
          <Seg<MotionPref>
            value={motion}
            label={t.motion}
            onChange={(m) => {
              setMotionPref(m);
              setMotion(m);
            }}
            options={[["system", t.useWindows], ["full", t.motionFull], ["reduced", t.motionReduced]]}
          />
        </div>

        {cap("about", "ABOUT")}
        <div className="srow">
          <span className="rl">
            <span className="rt">{t.tourRow}</span>
            <span className="rd">{t.tourRowSub}</span>
          </span>
          <Button className="w1" onClick={props.onTour}>{t.tourShow}</Button>
        </div>
        <div className="srow">
          <span className="rl">
            <span className="rt">{t.appName}</span>
            {version && <span className="rd tnum">{t.versionText(version)}</span>}
          </span>
          <span className="h8" style={{ flexWrap: "wrap" }}>
            <Button kind="text" onClick={() => void api.openDoc("license")}>{t.docLicense}</Button>
            <Button kind="text" onClick={() => void api.openDoc("third-party")}>{t.docThirdParty}</Button>
            <Button kind="text" onClick={() => void api.openDoc("privacy")}>{t.docPrivacy}</Button>
            <Button kind="text" onClick={() => void api.openDoc("github")}>{t.docGithub}</Button>
          </span>
        </div>
      </div>
    </main>
  );
}
