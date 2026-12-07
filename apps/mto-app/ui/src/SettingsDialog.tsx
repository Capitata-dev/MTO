// 設定：いま使えるのはライブラリのフォルダーと FFmpeg の場所。ほかの項目は、働く部分ができてから足す。
import { open } from "@tauri-apps/plugin-dialog";
import { api, type Settings } from "./api";
import { Button, Dialog } from "./ui";
import { t } from "./text";

export function SettingsDialog(props: {
  settings: Settings;
  onChange: (s: Settings) => void;
  onChooseLibrary: (path: string) => void;
  onClose: () => void;
}) {
  const { settings } = props;
  return (
    <Dialog
      title={t.settings}
      width={760}
      onClose={props.onClose}
      foot={
        <>
          <span />
          <Button kind="primary" large className="w1" onClick={props.onClose}>{t.close}</Button>
        </>
      }
    >
      <div className="f">
        <span className="k">{t.libraryFolder}</span>
        <span className="v16" style={{ gap: 8, alignItems: "flex-start" }}>
          <span className="t-body" style={{ wordBreak: "break-all", paddingTop: 6 }}>{settings.library ?? "—"}</span>
          <Button
            onClick={async () => {
              const dir = await open({ directory: true, multiple: false });
              if (typeof dir === "string") props.onChooseLibrary(dir);
            }}
          >
            {settings.library ? t.changeFolder : t.chooseFolder}
          </Button>
        </span>
      </div>
      <div className="f brk">
        <span className="k">{t.ffmpegLocation}</span>
        <span className="v16" style={{ gap: 8, alignItems: "flex-start" }}>
          <span className="t-body tnum" style={{ wordBreak: "break-all", paddingTop: 6 }}>{settings.ffmpeg ?? t.ffmpegAuto}</span>
          <span className="t-sub mute">{t.ffmpegSub}</span>
          <span className="h8">
            <Button
              onClick={async () => {
                const f = await open({ multiple: false, directory: false, filters: [{ name: "ffmpeg", extensions: ["exe"] }] });
                if (typeof f === "string") props.onChange(await api.setFfmpeg(f));
              }}
            >
              {t.locateFfmpeg}
            </Button>
            {settings.ffmpeg && <Button kind="text" onClick={async () => props.onChange(await api.setFfmpeg(null))}>{t.ffmpegAuto}</Button>}
          </span>
        </span>
      </div>
    </Dialog>
  );
}
