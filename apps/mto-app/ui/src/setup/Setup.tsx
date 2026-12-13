// インストーラーの画面。セットアップ（apps/mto-setup）の WebView2 の中で動き、window.ipc でやり取りする。
// ブラウザーで開いたときは、時間で進める見本になる：?mode=install（既定）/ update / uninstall、?fail=1 で途中で失敗する。
import { useEffect, useRef, useState } from "react";
import { Button, Check, Icon } from "../ui";
import licenseMd from "../../../../../LICENSE.md?raw";
import "./setup.css";

type Mode = "install" | "update" | "uninstall";
type Info = { mode: Mode; version: string; old?: string | null; installDir: string; exportDir: string };
type Msg =
  | ({ type: "info" } & Info)
  | { type: "progress"; step: string; p: number }
  | { type: "done"; exported?: boolean }
  | { type: "error"; path?: string | null; detail: string; broken: boolean };

declare global {
  interface Window {
    ipc?: { postMessage(s: string): void };
    __setup?: (m: Msg) => void;
  }
}

const host = window.ipc;
const send = (cmd: Record<string, unknown>) => host?.postMessage(JSON.stringify(cmd));

// Markdown の記号（見出しの #）を外して、文章として見せる。
const license = licenseMd.replace(/^#+\s*/gm, "").trim();

const ja = navigator.language.toLowerCase().startsWith("ja");
const T = ja
  ? {
      steps: { install: ["ようこそ", "ライセンス", "インストール", "完了"], update: ["ようこそ", "ライセンス", "更新", "完了"], uninstall: ["確認", "アンインストール", "完了"] },
      installTo: (d: string) => `${d} にインストールします。`,
      updateBody: "Music Take-Out を更新します。設定とライブラリは維持されます。",
      also: "FFmpeg と、MTO Link との接続用サービスも自動でインストールされます。",
      license: "ライセンス",
      agree: "ライセンスに同意する",
      next: "次へ",
      back: "戻る",
      install: "インストール",
      update: "更新",
      uninstall: "アンインストール",
      done: "完了",
      close: "閉じる",
      minimize: "最小化",
      working: { install: "インストールしています", update: "更新しています", uninstall: "アンインストールしています" },
      failed: { install: "インストールできませんでした", update: "更新できませんでした", uninstall: "アンインストールできませんでした" },
      finished: { install: "インストールしました", update: "更新しました", uninstall: "アンインストールしました" },
      launch: "Music Take-Out を起動する",
      uninstallTitle: "Music Take-Out をアンインストール",
      keepsMusic: "音楽ファイルは削除されません。",
      exportIt: "設定とプレイリストを書き出す",
      exportTo: (d: string) => `${d} に保存します`,
      exported: "設定とプレイリストを書き出しました",
      openFolder: "フォルダーを開く",
      broken: "セットアップのファイルが壊れています。ダウンロードし直してください。",
      work: (m: Mode): Record<string, string> =>
        m === "uninstall"
          ? { export: "設定とプレイリストを書き出しています", service: "MTO Link のサービスを削除しています", app: "アプリを削除しています", data: "設定と記録を削除しています" }
          : m === "update"
            ? { verify: "ファイルを確認しています", close: "Music Take-Out を閉じています", app: "アプリを更新しています", ffmpeg: "FFmpeg を更新しています", service: "MTO Link のサービスを更新しています", start: "スタートメニューに登録しています" }
            : { verify: "ファイルを確認しています", close: "Music Take-Out を閉じています", app: "アプリをインストールしています", ffmpeg: "FFmpeg をインストールしています", service: "MTO Link のサービスをインストールしています", start: "スタートメニューに登録しています" },
    }
  : {
      steps: { install: ["Welcome", "License", "Install", "Done"], update: ["Welcome", "License", "Update", "Done"], uninstall: ["Confirm", "Uninstall", "Done"] },
      installTo: (d: string) => `Installs to ${d}.`,
      updateBody: "Updates Music Take-Out. Settings and library are kept.",
      also: "FFmpeg and the MTO Link connection service are installed automatically.",
      license: "License",
      agree: "I accept the license",
      next: "Next",
      back: "Back",
      install: "Install",
      update: "Update",
      uninstall: "Uninstall",
      done: "Done",
      close: "Close",
      minimize: "Minimize",
      working: { install: "Installing", update: "Updating", uninstall: "Uninstalling" },
      failed: { install: "Couldn’t install", update: "Couldn’t update", uninstall: "Couldn’t uninstall" },
      finished: { install: "Installed", update: "Updated", uninstall: "Uninstalled" },
      launch: "Open Music Take-Out",
      uninstallTitle: "Uninstall Music Take-Out",
      keepsMusic: "Music files stay.",
      exportIt: "Export settings and playlists",
      exportTo: (d: string) => `Saved to ${d}`,
      exported: "Settings and playlists exported",
      openFolder: "Open folder",
      broken: "Setup file is corrupted. Download it again.",
      work: (m: Mode): Record<string, string> =>
        m === "uninstall"
          ? { export: "Exporting settings and playlists", service: "Removing the MTO Link service", app: "Removing the app", data: "Removing settings and records" }
          : { verify: "Checking files", close: "Closing Music Take-Out", app: m === "update" ? "Updating the app" : "Installing the app", ffmpeg: m === "update" ? "Updating FFmpeg" : "Installing FFmpeg", service: m === "update" ? "Updating the MTO Link service" : "Installing the MTO Link service", start: "Adding to Start" },
    };

// ブラウザーで見るときの見本。
const q = new URLSearchParams(location.search);
const sample: Info = {
  mode: (q.get("mode") ?? "install") as Mode,
  version: "0.1.1",
  old: "0.1.0",
  installDir: "C:\\Program Files\\Music Take-Out",
  exportDir: ja ? "ドキュメント\\Music Take-Out" : "Documents\\Music Take-Out",
};

export function Setup() {
  const [info, setInfo] = useState<Info | null>(host ? null : sample);
  const [step, setStep] = useState(0);
  const [agree, setAgree] = useState(false);
  const [launch, setLaunch] = useState(true);
  const [exportFirst, setExportFirst] = useState(true);
  const [p, setP] = useState(0);
  const [now, setNow] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [exported, setExported] = useState(false);
  const mode = info?.mode ?? "install";
  const steps = T.steps[mode];
  const working = mode === "uninstall" ? step === 1 : step === 2;
  const done = step === steps.length - 1;
  const work = T.work(mode);
  const workRef = useRef(work);
  workRef.current = work;

  // セットアップから届くもの。
  useEffect(() => {
    if (!host) return;
    window.__setup = (m) => {
      if (m.type === "info") setInfo(m);
      else if (m.type === "progress") {
        setP(m.p);
        const label = workRef.current[m.step];
        if (label) setNow(label);
      } else if (m.type === "done") {
        setExported(!!m.exported);
        setStep((s) => s + 1);
      } else if (m.type === "error") setError([m.path, m.broken ? T.broken : m.detail].filter(Boolean).join(": "));
    };
    send({ cmd: "ready" });
  }, []);

  // ブラウザーで見るときは、時間で進める。
  useEffect(() => {
    if (host || !working) return;
    const keys = Object.keys(work).filter((k) => mode === "uninstall" || k !== "close").filter((k) => exportFirst || k !== "export");
    const t0 = performance.now();
    let raf = 0;
    const tick = () => {
      const v = Math.min(1, (performance.now() - t0) / 4200);
      setP(v);
      setNow(work[keys[Math.min(keys.length - 1, Math.floor(v * keys.length))]]);
      if (q.get("fail") === "1" && v > 0.55) return setError("C:\\Program Files\\Music Take-Out\\ffmpeg\\ffmpeg.exe: アクセスが拒否されました。 (os error 5)");
      if (v < 1) raf = requestAnimationFrame(tick);
      else {
        setExported(exportFirst);
        setStep((s) => s + 1);
      }
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [working]);

  const begin = () => {
    setP(0);
    setNow("");
    setStep((s) => s + 1);
    send({ cmd: "start", export: exportFirst });
  };

  if (!info) return <div className="su" />;

  return (
    <div className="su">
      <header className="su-top" onMouseDown={(e) => e.button === 0 && !(e.target as HTMLElement).closest("button") && send({ cmd: "drag" })}>
        <span className="logo">Music Take-Out</span>
        <span className="su-win">
          <button type="button" aria-label={T.minimize} title={T.minimize} onClick={() => send({ cmd: "minimize" })}>
            <Icon name="remove" size={18} />
          </button>
          <button type="button" className="x" aria-label={T.close} title={T.close} disabled={working && !error} onClick={() => send({ cmd: "close" })}>
            <Icon name="close" size={18} />
          </button>
        </span>
      </header>
      <nav className="su-steps" aria-label={ja ? "手順" : "Steps"}>
        {steps.map((s, i) => (
          <span key={s} className={i === step ? "on" : i < step ? "past" : undefined} aria-current={i === step ? "step" : undefined}>
            {s}
          </span>
        ))}
      </nav>
      <main className="su-main">
        {mode !== "uninstall" && step === 0 && (
          <>
            {mode === "update" && info.old ? (
              <div className="su-ver">
                <span className="n-hero mute">{info.old}</span>
                <Icon name="arrow_forward" size={24} className="mute" />
                <span className="n-hero">{info.version}</span>
              </div>
            ) : (
              <span className="n-hero su-ver">{info.version}</span>
            )}
            <p className="t-body">{mode === "update" ? T.updateBody : T.installTo(info.installDir)}</p>
            <p className="t-sub">{T.also}</p>
          </>
        )}
        {mode !== "uninstall" && step === 1 && (
          <>
            <h1 className="t-title">{T.license}</h1>
            <pre className="su-license efade t-sub">{license}</pre>
            <Check checked={agree} onChange={setAgree}>{T.agree}</Check>
          </>
        )}
        {mode === "uninstall" && step === 0 && (
          <>
            <h1 className="t-title">{T.uninstallTitle}</h1>
            <p className="t-sub">{T.keepsMusic}</p>
            <div className="su-opt">
              <Check checked={exportFirst} onChange={setExportFirst}>{T.exportIt}</Check>
              <span className="t-sub">{T.exportTo(info.exportDir)}</span>
            </div>
          </>
        )}
        {working && (
          <>
            <h1 className="t-title">{error ? T.failed[mode] : T.working[mode]}</h1>
            <div className="c-prog su-prog" role="progressbar" aria-valuenow={Math.round(p * 100)} aria-valuemin={0} aria-valuemax={100}>
              <div className="c-prog-fill" style={{ transform: `translateX(${(p - 1) * 100}%)` }} />
            </div>
            {error ? <p className="t-sub err su-error">{error}</p> : <p className="t-sub">{now}</p>}
          </>
        )}
        {done && (
          <>
            <h1 className="t-title">{T.finished[mode]}</h1>
            {mode === "uninstall" ? (
              exported && (
                <div className="su-opt">
                  <span className="t-sub">{T.exported}</span>
                  <span>
                    <Button icon="folder_open" onClick={() => send({ cmd: "openFolder" })}>{T.openFolder}</Button>
                  </span>
                </div>
              )
            ) : (
              <Check checked={launch} onChange={setLaunch}>{T.launch}</Check>
            )}
          </>
        )}
      </main>
      <footer className="su-foot">
        {!working && !done && step > 0 && <Button kind="text" onClick={() => setStep((s) => s - 1)}>{T.back}</Button>}
        {!working && !done && mode !== "uninstall" && step === 0 && <Button kind="primary" large className="w1" onClick={() => setStep(1)}>{T.next}</Button>}
        {!working && !done && mode !== "uninstall" && step === 1 && (
          <Button kind="primary" large className="w1" disabled={!agree} onClick={begin}>{mode === "update" ? T.update : T.install}</Button>
        )}
        {!working && !done && mode === "uninstall" && <Button kind="primary" large className="w1" onClick={begin}>{T.uninstall}</Button>}
        {working && error && <Button kind="primary" large className="w1" onClick={() => send({ cmd: "close" })}>{T.close}</Button>}
        {done && <Button kind="primary" large className="w1" onClick={() => send({ cmd: "finish", launch: mode !== "uninstall" && launch })}>{T.done}</Button>}
      </footer>
    </div>
  );
}
