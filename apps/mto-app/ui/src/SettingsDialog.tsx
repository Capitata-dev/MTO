// 設定: ライブラリのフォルダと FFmpeg の場所。
import { open } from "@tauri-apps/plugin-dialog";
import { api, type Settings } from "./api";
import { t } from "./text";

export function SettingsDialog(props: {
  settings: Settings;
  onChange: (s: Settings) => void;
  onChooseLibrary: (path: string) => void;
  onClose: () => void;
}) {
  const { settings } = props;
  return (
    <div className="dialog-backdrop" onMouseDown={(e) => e.target === e.currentTarget && props.onClose()}>
      <div className="dialog" role="dialog" aria-modal="true" aria-labelledby="settings-title" style={{ width: 640 }}>
        <div style={{ padding: "36px 44px 28px", borderBottom: "1px solid var(--line)", display: "flex", flexDirection: "column", gap: 10 }}>
          <span className="label">MUSIC TAKE-OUT</span>
          <span id="settings-title" style={{ fontSize: 24, fontWeight: 400 }}>{t.settings}</span>
        </div>
        <div style={{ padding: "32px 44px", display: "flex", flexDirection: "column", gap: 28 }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <span className="sub" style={{ fontSize: 13 }}>{t.libraryFolder}</span>
            <span style={{ fontSize: 13, wordBreak: "break-all" }}>{settings.library ?? t.noLibrary}</span>
            <div>
              <button
                className="btn"
                onClick={async () => {
                  const dir = await open({ directory: true, multiple: false });
                  if (typeof dir === "string") props.onChooseLibrary(dir);
                }}
              >
                {t.chooseFolder}
              </button>
            </div>
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <span className="sub" style={{ fontSize: 13 }}>{t.ffmpeg}</span>
            <span className="n" style={{ fontSize: 12, wordBreak: "break-all" }}>{settings.ffmpeg ?? t.ffmpegAuto}</span>
            <div style={{ display: "flex", gap: 12 }}>
              <button
                className="btn"
                onClick={async () => {
                  const f = await open({ multiple: false, directory: false, filters: [{ name: "ffmpeg", extensions: ["exe"] }] });
                  if (typeof f === "string") props.onChange(await api.setFfmpeg(f));
                }}
              >
                {t.chooseFile}
              </button>
              {settings.ffmpeg && (
                <button className="btn-text" onClick={async () => props.onChange(await api.setFfmpeg(null))}>{t.ffmpegAuto}</button>
              )}
            </div>
          </div>
          <div style={{ display: "flex", justifyContent: "flex-end", borderTop: "1px solid var(--line)", paddingTop: 24 }}>
            <button className="btn-primary" style={{ height: 44, padding: "0 32px", fontSize: 13 }} onClick={props.onClose}>{t.close}</button>
          </div>
        </div>
      </div>
    </div>
  );
}
