// 設定の画面（中央の欄）。いまはライブラリ / 同期と変換 / 機器 / このアプリについて。
// CD・再生・通知・表示と言語は、働く部分ができる段階で足す。
import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type DeviceView, type FfmpegInfo, type Settings } from "./api";
import { Button, Icon, Seg } from "./ui";
import { kindIcon, t } from "./text";

type Tab = "library" | "sync" | "devices" | "about";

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
  const refs = useRef<Partial<Record<Tab, HTMLElement | null>>>({});

  useEffect(() => {
    setFfmpeg(null);
    setFfmpegError(null);
    api.ffmpegInfo().then(setFfmpeg, (e) => setFfmpegError(String(e)));
  }, [settings.ffmpeg]);
  useEffect(() => {
    api.appVersion().then(setVersion, () => setVersion(""));
  }, []);

  const go = (v: Tab) => {
    setTab(v);
    refs.current[v]?.scrollIntoView({ behavior: "smooth", block: "start" });
  };
  const registered = props.devices.filter((d) => d.settings && d.id);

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
            ["sync", t.tabSync],
            ["devices", t.tabDevices],
            ["about", t.tabAbout],
          ]}
        />
      </div>

      <div style={{ display: "flex", flexDirection: "column" }}>
        <span className="t-cap" ref={(e) => void (refs.current.library = e)} style={{ marginBottom: 4 }}>LIBRARY</span>
        <div className="srow">
          <span className="rl"><span className="rt">{t.libraryFolder}</span></span>
          <span className="h8">
            <ReadField icon="folder" text={settings.library ?? "—"} />
            <Button
              className="w1"
              onClick={async () => {
                const dir = await open({ directory: true, multiple: false });
                if (typeof dir === "string") props.onChooseLibrary(dir);
              }}
            >
              {settings.library ? t.change : t.chooseFolder}
            </Button>
          </span>
        </div>

        <span className="t-cap" ref={(e) => void (refs.current.sync = e)} style={{ margin: "28px 0 4px" }}>SYNC &amp; CONVERSION</span>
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
                  const f = await open({ multiple: false, directory: false, filters: [{ name: "ffmpeg", extensions: ["exe"] }] });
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

        <span className="t-cap" ref={(e) => void (refs.current.devices = e)} style={{ margin: "28px 0 4px" }}>DEVICES</span>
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

        <span className="t-cap" ref={(e) => void (refs.current.about = e)} style={{ margin: "28px 0 4px" }}>ABOUT</span>
        <div className="srow">
          <span className="rl">
            <span className="rt">{t.appName}</span>
            {version && <span className="rd tnum">{t.versionText(version)}</span>}
          </span>
          <span />
        </div>
        <div className="srow">
          <span className="rl">
            <span className="rt">{t.tourRow}</span>
            <span className="rd">{t.tourRowSub}</span>
          </span>
          <Button className="w1" onClick={props.onTour}>{t.tourShow}</Button>
        </div>
      </div>
    </main>
  );
}
