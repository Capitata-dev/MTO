// 機器の登録（新しい機器）と、設定の変更（登録済みの機器）。
import { useEffect, useMemo, useState } from "react";
import { api, bytesParts, type DeviceKind, type DeviceSettings, type DeviceView, type InfoEncoding, type MusicDirCandidate, type PresetName, type Scope } from "./api";
import { IconError } from "./icons";
import { infoEncodingLabel, kindLabel, presetLabel, t } from "./text";

const KINDS: DeviceKind[] = ["android", "dap", "dap-dsd", "mp3-player"];
const PRESETS: PresetName[] = ["original", "flac", "mp3", "opus"];
const ENCODINGS: InfoEncoding[] = ["utf8", "source", "shift-jis", "none"];

function choiceBorder(i: number, cols: number): React.CSSProperties {
  return { borderLeft: i % cols !== 0 ? "1px solid var(--line)" : undefined, borderTop: i >= cols ? "1px solid var(--line)" : undefined };
}

export function RegisterDialog(props: {
  device: DeviceView;
  mode: "new" | "edit";
  librarySongs: number;
  onClose: () => void;
  onIgnore: (stableId: string) => void;
  onSaved: (id: string | null) => void;
}) {
  const { device, mode } = props;
  const existing = device.settings;
  const [step, setStep] = useState<1 | 2>(1);
  const [name, setName] = useState(existing?.name ?? device.info?.device_name ?? "");
  const [kind, setKind] = useState<DeviceKind>(existing?.kind ?? (device.info?.transport === "mtp" ? "android" : "dap"));
  const [preset, setPreset] = useState<PresetName>(existing?.preset ?? "original");
  const [infoEncoding, setInfoEncoding] = useState<InfoEncoding>(existing?.info_encoding ?? "utf8");
  const [candidates, setCandidates] = useState<MusicDirCandidate[] | null>(null);
  const [folderChoice, setFolderChoice] = useState<string>("__other");
  const [otherFolder, setOtherFolder] = useState(existing?.music_dir ?? "");
  const [scopeAll, setScopeAll] = useState(existing ? existing.scope.kind === "all" : true);
  const [estimates, setEstimates] = useState<Partial<Record<PresetName, number>>>({});
  const [details, setDetails] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!device.connected || !device.info) {
      setCandidates([]);
      setFolderChoice("__other");
      return;
    }
    api.musicDirs(device.info.target).then(
      (c) => {
        setCandidates(c);
        const hit = existing ? c.find((x) => x.path === existing.music_dir) : c.find((x) => x.preferred);
        setFolderChoice(hit ? hit.path : existing ? "__other" : c[0]?.path ?? "__other");
      },
      (e) => {
        setCandidates([]);
        setError(String(e));
      },
    );
  }, [device, existing]);

  useEffect(() => {
    api.estimatePresets(kind).then(setEstimates, () => setEstimates({}));
  }, [kind]);

  const musicDir = folderChoice === "__other" ? otherFolder.trim().replace(/\\/g, "/").replace(/^\/+|\/+$/g, "") : folderChoice;
  const songsInside = useMemo(() => (candidates ?? []).reduce((n, c) => n + c.songs, 0), [candidates]);

  const build = (scope: Scope): DeviceSettings => ({
    name: name.trim() || device.info?.device_name || "",
    kind,
    preset,
    music_dir: musicDir,
    info_encoding: infoEncoding,
    scope,
    last_sync: existing?.last_sync ?? null,
    last_seen: existing?.last_seen ?? null,
  });

  const save = async (scope: Scope) => {
    setBusy(true);
    setError(null);
    try {
      if (mode === "edit" && device.id) {
        await api.updateDevice(device.id, build(scope));
        props.onSaved(device.id);
      } else if (device.info) {
        const id = await api.registerDevice(device.info.target, build(scope));
        props.onSaved(id);
      }
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };

  const total = device.info?.total_bytes ?? existing?.last_seen?.total_bytes ?? 0;
  const [capN, capU] = bytesParts(total);

  return (
    <div className="dialog-backdrop" onMouseDown={(e) => e.target === e.currentTarget && !busy && props.onClose()}>
      <div className="dialog" role="dialog" aria-modal="true" aria-labelledby="reg-title">
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-end", gap: 24, padding: "36px 44px 28px", borderBottom: "1px solid var(--line)" }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <span className="label">DEVICES</span>
            <span id="reg-title" style={{ fontSize: 24, fontWeight: 400 }}>{mode === "new" ? t.newDevice : t.editDevice}</span>
          </div>
          <div style={{ display: "flex", gap: 32, alignItems: "flex-end" }}>
            {total > 0 && (
              <span style={{ display: "flex", flexDirection: "column", gap: 4, alignItems: "flex-end" }}>
                <span><span className="n" style={{ fontSize: 32, fontWeight: 200, lineHeight: 1 }}>{capN}</span><span className="n sub"> {capU}</span></span>
                <span className="sub">{t.capacity}</span>
              </span>
            )}
            {device.connected && (
              <span style={{ display: "flex", flexDirection: "column", gap: 4, alignItems: "flex-end" }}>
                <span><span className="n" style={{ fontSize: 32, fontWeight: 200, lineHeight: 1 }}>{songsInside}</span><span className="sub">{t.songs}</span></span>
                <span className="sub">{t.songsInside}</span>
              </span>
            )}
            {device.info && (
              <span className="sub" style={{ lineHeight: 1.7, textAlign: "right" }}>
                {device.info.device_name}<br />
                <span className="n">{device.info.transport === "mtp" ? `MTP · ${device.info.storage_name}` : `USB · ${device.info.storage_name}`}</span>
              </span>
            )}
          </div>
        </div>

        {step === 1 ? (
          <form style={{ padding: "32px 44px", display: "flex", flexDirection: "column", gap: 28 }} onSubmit={(e) => e.preventDefault()}>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 24 }}>
              <label style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <span className="sub" style={{ fontSize: 13 }}>{t.name}</span>
                <input className="input" value={name} onChange={(e) => setName(e.target.value)} style={{ fontSize: 15 }} />
              </label>
              <label style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <span className="sub" style={{ fontSize: 13 }}>{t.folder}</span>
                <select className="select" value={folderChoice} onChange={(e) => setFolderChoice(e.target.value)}>
                  {(candidates ?? []).map((c) => (
                    <option key={c.path || "__top"} value={c.path}>
                      {(c.path || t.topLevel) + `（${c.songs}${t.songs}あり）`}
                    </option>
                  ))}
                  <option value="__other">{t.otherFolder}</option>
                </select>
                {folderChoice === "__other" && (
                  <input className="input" value={otherFolder} placeholder={t.otherFolderHint} onChange={(e) => setOtherFolder(e.target.value)} />
                )}
              </label>
            </div>

            <fieldset style={{ margin: 0, padding: 0, border: 0 }}>
              <legend className="sub" style={{ padding: "0 0 10px", fontSize: 13 }}>{t.kind}</legend>
              <div className="choice-grid" role="radiogroup" style={{ gridTemplateColumns: "repeat(4, minmax(0, 1fr))" }}>
                {KINDS.map((k, i) => (
                  <button key={k} type="button" role="radio" aria-checked={kind === k} className="choice" style={choiceBorder(i, 4)} onClick={() => setKind(k)}>
                    <span style={{ fontSize: 14, fontWeight: 400 }}>{kindLabel[k][0]}</span>
                    <span className="n sub" style={{ fontSize: 11 }}>{kindLabel[k][1]}</span>
                  </button>
                ))}
              </div>
            </fieldset>

            <fieldset style={{ margin: 0, padding: 0, border: 0 }}>
              <legend className="sub" style={{ padding: "0 0 10px", fontSize: 13 }}>{t.sound}</legend>
              <div className="choice-grid" role="radiogroup" style={{ gridTemplateColumns: "repeat(2, minmax(0, 1fr))" }}>
                {PRESETS.map((p, i) => {
                  const est = estimates[p];
                  const [n, u] = est !== undefined ? bytesParts(est) : ["–", ""];
                  return (
                    <button key={p} type="button" role="radio" aria-checked={preset === p} className="choice" style={choiceBorder(i, 2)} onClick={() => setPreset(p)}>
                      <span style={{ display: "flex", justifyContent: "space-between", alignItems: "baseline" }}>
                        <span style={{ fontSize: 14, fontWeight: 400 }}>{presetLabel[p][0]}</span>
                        <span>
                          <span className="sub">{t.about}</span>
                          <span className="n" style={{ fontSize: 22, fontWeight: 300 }}> {n}</span>
                          <span className="n sub"> {u}</span>
                        </span>
                      </span>
                      <span className="sub" style={{ lineHeight: 1.6 }}>{presetLabel[p][1]}</span>
                    </button>
                  );
                })}
              </div>
            </fieldset>

            <div>
              <button type="button" className="btn-text" onClick={() => setDetails((d) => !d)}>{t.details}</button>
              {details && (
                <label style={{ display: "flex", flexDirection: "column", gap: 10, maxWidth: 420 }}>
                  <span className="sub" style={{ fontSize: 13 }}>{t.infoEncoding}</span>
                  <select className="select" value={infoEncoding} onChange={(e) => setInfoEncoding(e.target.value as InfoEncoding)}>
                    {ENCODINGS.map((e) => <option key={e} value={e}>{infoEncodingLabel[e]}</option>)}
                  </select>
                  <span className="sub" style={{ lineHeight: 1.7 }}>{t.infoEncodingHint}</span>
                </label>
              )}
            </div>

            {error && <span className="message"><IconError />{error}</span>}

            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", borderTop: "1px solid var(--line)", paddingTop: 24 }}>
              {mode === "new" && device.info ? (
                <button type="button" className="btn-text" onClick={() => props.onIgnore(device.info!.stable_id)}>{t.ignore}</button>
              ) : <span />}
              <div style={{ display: "flex", gap: 12 }}>
                <button type="button" className="btn" onClick={props.onClose}>{mode === "new" ? t.later : t.close}</button>
                {mode === "new" ? (
                  <button type="button" className="btn-primary" style={{ height: 44, padding: "0 32px", fontSize: 13 }} disabled={folderChoice === "__other" && !musicDir} onClick={() => setStep(2)}>
                    {t.nextScope}
                  </button>
                ) : (
                  <button type="button" className="btn-primary" style={{ height: 44, padding: "0 32px", fontSize: 13 }} disabled={busy} onClick={() => save(existing!.scope)}>
                    {t.save}
                  </button>
                )}
              </div>
            </div>
          </form>
        ) : (
          <div style={{ padding: "32px 44px", display: "flex", flexDirection: "column", gap: 28 }}>
            <span style={{ fontSize: 16, fontWeight: 400 }}>{t.scopeQuestion}</span>
            <div className="choice-grid" role="radiogroup" style={{ gridTemplateColumns: "repeat(2, minmax(0, 1fr))" }}>
              <button type="button" role="radio" aria-checked={scopeAll} className="choice" onClick={() => setScopeAll(true)}>
                <span style={{ display: "flex", justifyContent: "space-between", alignItems: "baseline" }}>
                  <span style={{ fontSize: 14, fontWeight: 400 }}>{t.scopeAll}</span>
                  <span><span className="n" style={{ fontSize: 22, fontWeight: 300 }}>{props.librarySongs}</span><span className="sub">{t.songs}</span></span>
                </span>
                <span className="sub" style={{ lineHeight: 1.6 }}>{t.scopeAllDesc}</span>
              </button>
              <button type="button" role="radio" aria-checked={!scopeAll} className="choice" style={choiceBorder(1, 2)} onClick={() => setScopeAll(false)}>
                <span style={{ fontSize: 14, fontWeight: 400 }}>{t.scopePick}</span>
                <span className="sub" style={{ lineHeight: 1.6 }}>{t.scopePickDesc}</span>
              </button>
            </div>
            {error && <span className="message"><IconError />{error}</span>}
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", borderTop: "1px solid var(--line)", paddingTop: 24 }}>
              <button type="button" className="btn-text" onClick={() => setStep(1)}>{t.back}</button>
              <button type="button" className="btn-primary" style={{ height: 44, padding: "0 32px", fontSize: 13 }} disabled={busy} onClick={() => save(scopeAll ? { kind: "all" } : { kind: "albums", albums: [] })}>
                {t.done2}
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
