// ホーム画面。左に機器の一覧、右に選んだ機器の情報と同期。
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Badge,
  Body1,
  Button,
  Caption1,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Divider,
  Dropdown,
  Field,
  Input,
  MessageBar,
  MessageBarBody,
  Option,
  ProgressBar,
  Radio,
  RadioGroup,
  Spinner,
  Subtitle1,
  Subtitle2,
  Text,
  Title3,
  makeStyles,
  tokens,
} from "@fluentui/react-components";
import { open } from "@tauri-apps/plugin-dialog";
import {
  api,
  formatBytes,
  type DeviceKind,
  type DeviceSettings,
  type DeviceView,
  type InfoEncoding,
  type MusicDirCandidate,
  type OutcomeView,
  type PlanView,
  type PresetName,
  type Settings,
} from "./api";
import { infoEncodingLabel, kindLabel, presetLabel, t } from "./text";

const useStyles = makeStyles({
  root: { display: "flex", height: "100%", fontFamily: tokens.fontFamilyBase },
  side: {
    width: "280px",
    flexShrink: 0,
    display: "flex",
    flexDirection: "column",
    gap: tokens.spacingVerticalS,
    padding: tokens.spacingHorizontalM,
    backgroundColor: tokens.colorNeutralBackground2,
    borderRight: `1px solid ${tokens.colorNeutralStroke2}`,
    overflowY: "auto",
  },
  sideHead: { display: "flex", alignItems: "center", justifyContent: "space-between" },
  item: {
    display: "flex",
    flexDirection: "column",
    alignItems: "flex-start",
    gap: "2px",
    padding: `${tokens.spacingVerticalS} ${tokens.spacingHorizontalM}`,
    borderRadius: tokens.borderRadiusMedium,
    cursor: "pointer",
    border: "none",
    textAlign: "left",
    backgroundColor: "transparent",
    color: tokens.colorNeutralForeground1,
    ":hover": { backgroundColor: tokens.colorSubtleBackgroundHover },
  },
  itemSelected: { backgroundColor: tokens.colorSubtleBackgroundSelected },
  main: { flexGrow: 1, padding: tokens.spacingHorizontalXXL, overflowY: "auto", display: "flex", flexDirection: "column", gap: tokens.spacingVerticalL },
  grid: { display: "grid", gridTemplateColumns: "max-content 1fr", columnGap: tokens.spacingHorizontalXL, rowGap: tokens.spacingVerticalS },
  label: { color: tokens.colorNeutralForeground3 },
  actions: { display: "flex", gap: tokens.spacingHorizontalS },
  planGrid: { display: "grid", gridTemplateColumns: "1fr max-content", rowGap: "4px", maxWidth: "480px" },
  list: { margin: 0, paddingLeft: "1.2em", maxHeight: "160px", overflowY: "auto" },
  empty: { color: tokens.colorNeutralForeground3, padding: tokens.spacingVerticalM },
});

export function App() {
  const s = useStyles();
  const [settings, setSettings] = useState<Settings | null>(null);
  const [devices, setDevices] = useState<DeviceView[] | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [registering, setRegistering] = useState<DeviceView | null>(null);
  const [showSettings, setShowSettings] = useState(false);

  const refresh = useCallback(async () => {
    setDevices(null);
    try {
      const [st, ds] = await Promise.all([api.getSettings(), api.listDevices()]);
      setSettings(st);
      setDevices(ds);
      setSelected((cur) => (cur && ds.some((d) => d.info.target === cur) ? cur : (ds[0]?.info.target ?? null)));
    } catch (e) {
      setError(String(e));
      setDevices([]);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const current = devices?.find((d) => d.info.target === selected) ?? null;

  const chooseLibrary = async () => {
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir === "string") setSettings(await api.setLibrary(dir));
  };

  return (
    <div className={s.root}>
      <nav className={s.side}>
        <Subtitle2>{t.library}</Subtitle2>
        <Caption1 style={{ wordBreak: "break-all" }}>{settings?.library ?? t.noLibrary}</Caption1>
        <div className={s.actions}>
          <Button size="small" onClick={chooseLibrary}>{t.chooseLibrary}</Button>
          <Button size="small" appearance="subtle" onClick={() => setShowSettings(true)}>{t.settings}</Button>
        </div>
        <Divider />
        <div className={s.sideHead}>
          <Subtitle2>{t.players}</Subtitle2>
          <Button size="small" appearance="subtle" onClick={refresh}>{t.refresh}</Button>
        </div>
        {devices === null && <Spinner size="small" />}
        {devices?.length === 0 && <Caption1 className={s.empty}>{t.noPlayers}</Caption1>}
        {devices?.map((d) => (
          <button
            key={d.info.target}
            className={`${s.item} ${d.info.target === selected ? s.itemSelected : ""}`}
            onClick={() => setSelected(d.info.target)}
          >
            <Body1>{d.settings?.name ?? d.info.device_name}</Body1>
            <Caption1 className={s.label}>
              {d.info.transport === "mtp" ? t.mtp : t.drive} · {d.info.storage_name}{" "}
              {!d.settings && <Badge size="small" appearance="tint">{t.notRegistered}</Badge>}
            </Caption1>
          </button>
        ))}
      </nav>

      <main className={s.main}>
        {error && (
          <MessageBar intent="error">
            <MessageBarBody>{error}</MessageBarBody>
          </MessageBar>
        )}
        {current ? (
          <DeviceDetail
            key={current.info.target}
            device={current}
            settings={settings}
            onRegister={() => setRegistering(current)}
          />
        ) : (
          devices && devices.length > 0 && <Text className={s.empty}>{t.noPlayers}</Text>
        )}
      </main>

      {registering && (
        <RegisterDialog
          device={registering}
          onClose={() => setRegistering(null)}
          onSaved={async () => {
            setRegistering(null);
            await refresh();
          }}
        />
      )}
      {showSettings && settings && (
        <SettingsDialog settings={settings} onChange={setSettings} onClose={() => setShowSettings(false)} />
      )}
    </div>
  );
}

function DeviceDetail({ device, settings, onRegister }: { device: DeviceView; settings: Settings | null; onRegister: () => void }) {
  const s = useStyles();
  const { info } = device;
  const used = info.total_bytes - info.free_bytes;
  const [plan, setPlan] = useState<PlanView | null>(null);
  const [busy, setBusy] = useState<"plan" | "sync" | null>(null);
  const [progress, setProgress] = useState<{ index: number; total: number; dest: string; note?: string } | null>(null);
  const [outcome, setOutcome] = useState<OutcomeView | null>(null);
  const [error, setError] = useState<string | null>(null);

  const last = device.settings?.last_sync;
  const lastText = last
    ? t.lastSyncValue(new Date(last.at * 1000).toLocaleString(), last.copied, last.failed)
    : t.never;

  const check = async () => {
    if (!device.id) return;
    setBusy("plan");
    setError(null);
    setOutcome(null);
    try {
      setPlan(await api.planSync(info.target, device.id));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const sync = async () => {
    if (!device.id) return;
    setBusy("sync");
    setError(null);
    setOutcome(null);
    const unlisten = await api.onProgress((e) => {
      if (e.kind === "start") setProgress({ index: e.index, total: e.total, dest: e.dest });
      if (e.kind === "encoding") setProgress((p) => (p ? { ...p, note: t.encoding(e.tag) } : p));
    });
    try {
      setOutcome(await api.startSync(info.target, device.id));
      setPlan(null);
    } catch (e) {
      setError(String(e));
    } finally {
      unlisten();
      setProgress(null);
      setBusy(null);
    }
  };

  const notEnough = plan && plan.free_bytes !== null && plan.bytes > plan.free_bytes;
  const nothing = plan && plan.copy + plan.update + plan.adopt === 0;

  return (
    <>
      <div>
        <Title3>{device.settings?.name ?? info.device_name}</Title3>
        {!device.settings && (
          <Body1 block style={{ marginTop: 4 }}>
            <Badge appearance="tint">{t.notRegistered}</Badge>
          </Body1>
        )}
      </div>

      <div className={s.grid}>
        <Text className={s.label}>{t.connection}</Text>
        <Text>{info.transport === "mtp" ? `${t.mtp} · ${info.device_name}` : t.drive}</Text>
        <Text className={s.label}>{t.storage}</Text>
        <div>
          <Text>{info.storage_name} — {t.free(formatBytes(info.free_bytes), formatBytes(info.total_bytes))}</Text>
          <ProgressBar value={info.total_bytes ? used / info.total_bytes : 0} thickness="large" style={{ maxWidth: 360, marginTop: 6 }} />
        </div>
        {device.settings && (
          <>
            <Text className={s.label}>{t.kind}</Text>
            <Text>{kindLabel[device.settings.kind]}</Text>
            <Text className={s.label}>{t.preset}</Text>
            <Text>{presetLabel[device.settings.preset]}</Text>
            <Text className={s.label}>{t.musicDir}</Text>
            <Text>{device.settings.music_dir || t.topLevel}</Text>
            <Text className={s.label}>{t.infoEncoding}</Text>
            <Text>{infoEncodingLabel[device.settings.info_encoding ?? "utf8"]}</Text>
            <Text className={s.label}>{t.lastSync}</Text>
            <Text>{lastText}</Text>
          </>
        )}
      </div>

      <div className={s.actions}>
        {device.settings ? (
          <>
            <Button appearance="primary" disabled={!!busy || !settings?.library} onClick={sync}>
              {busy === "sync" ? t.syncing : t.sync}
            </Button>
            <Button disabled={!!busy || !settings?.library} onClick={check}>{t.check}</Button>
            <Button appearance="subtle" disabled={!!busy} onClick={onRegister}>{t.edit}</Button>
          </>
        ) : (
          <Button appearance="primary" onClick={onRegister}>{t.register}</Button>
        )}
      </div>

      {!settings?.library && device.settings && (
        <MessageBar intent="warning"><MessageBarBody>{t.noLibrary}</MessageBarBody></MessageBar>
      )}
      {error && <MessageBar intent="error"><MessageBarBody>{error}</MessageBarBody></MessageBar>}
      {busy === "plan" && <Spinner size="small" />}

      {progress && (
        <div>
          <ProgressBar value={progress.total ? progress.index / progress.total : 0} />
          <Caption1 block style={{ marginTop: 4 }}>
            {progress.index + 1} / {progress.total} — {progress.dest}
          </Caption1>
          {progress.note && <Caption1 block>{progress.note}</Caption1>}
        </div>
      )}

      {outcome && (
        <MessageBar intent={outcome.failed.length ? "warning" : "success"}>
          <MessageBarBody>
            {t.done(outcome.copied, outcome.encoded)}
            {outcome.failed.length > 0 && <> {t.failed(outcome.failed.length)}</>}
          </MessageBarBody>
        </MessageBar>
      )}

      {plan && (
        <div>
          <Subtitle1>{t.plan}</Subtitle1>
          <div className={s.planGrid} style={{ marginTop: 8 }}>
            <Text>{t.planCopy}</Text><Text>{plan.copy}</Text>
            <Text>{t.planUpdate}</Text><Text>{plan.update}</Text>
            <Text>{t.planEncode}</Text><Text>{plan.to_encode}</Text>
            <Text>{t.planSkip}</Text><Text>{plan.skip}</Text>
            {plan.adopt > 0 && (<><Text>{t.planAdopt}</Text><Text>{plan.adopt}</Text></>)}
            {plan.conflict > 0 && (<><Text>{t.planConflict}</Text><Text>{plan.conflict}</Text></>)}
            {plan.orphans > 0 && (<><Text>{t.planOrphans}</Text><Text>{plan.orphans}</Text></>)}
            <Text>{t.planBytes}</Text><Text>{formatBytes(plan.bytes)}</Text>
          </div>
          {nothing && <Body1 block style={{ marginTop: 8 }}>{t.nothingToDo}</Body1>}
          {notEnough && <MessageBar intent="error" style={{ marginTop: 8 }}><MessageBarBody>{t.notEnoughSpace}</MessageBarBody></MessageBar>}
          {plan.ffmpeg_missing && <MessageBar intent="warning" style={{ marginTop: 8 }}><MessageBarBody>{t.ffmpegMissing}</MessageBarBody></MessageBar>}
          {plan.encodes.length > 0 && (
            <ul className={s.list}>
              {plan.encodes.map(([src, tag]) => (
                <li key={src}><Caption1>{src} → {tag}</Caption1></li>
              ))}
            </ul>
          )}
          {plan.conflicts.length > 0 && (
            <ul className={s.list}>
              {plan.conflicts.map((c) => (
                <li key={c}><Caption1>{c}</Caption1></li>
              ))}
            </ul>
          )}
        </div>
      )}
    </>
  );
}

function RegisterDialog({ device, onClose, onSaved }: { device: DeviceView; onClose: () => void; onSaved: () => void }) {
  const existing = device.settings;
  const defaultKind: DeviceKind = device.info.transport === "mtp" ? "android" : "dap";
  const [name, setName] = useState(existing?.name ?? device.info.device_name);
  const [kind, setKind] = useState<DeviceKind>(existing?.kind ?? defaultKind);
  const [preset, setPreset] = useState<PresetName>(existing?.preset ?? "original");
  const [infoEncoding, setInfoEncoding] = useState<InfoEncoding>(existing?.info_encoding ?? "utf8");
  const [candidates, setCandidates] = useState<MusicDirCandidate[] | null>(null);
  const [choice, setChoice] = useState<string>("__other");
  const [other, setOther] = useState(existing?.music_dir ?? "");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.musicDirs(device.info.target).then(
      (c) => {
        setCandidates(c);
        if (existing) {
          const hit = c.find((x) => x.path === existing.music_dir);
          setChoice(hit ? hit.path : "__other");
        } else {
          const pref = c.find((x) => x.preferred);
          setChoice(pref ? pref.path : "__other");
        }
      },
      (e) => {
        setCandidates([]);
        setError(String(e));
      },
    );
  }, [device.info.target, existing]);

  const musicDir = choice === "__other" ? other.trim().replace(/\\/g, "/").replace(/^\/+|\/+$/g, "") : choice;
  const kinds: DeviceKind[] = useMemo(() => ["android", "dap", "dap-dsd", "mp3-player"], []);
  const presets: PresetName[] = useMemo(() => ["original", "flac", "mp3", "opus"], []);
  const infoEncodings: InfoEncoding[] = useMemo(() => ["utf8", "source", "shift-jis", "none"], []);

  const save = async () => {
    setSaving(true);
    setError(null);
    const settings: DeviceSettings = {
      name: name.trim() || device.info.device_name,
      kind,
      preset,
      music_dir: musicDir,
      info_encoding: infoEncoding,
      last_sync: existing?.last_sync ?? null,
    };
    try {
      await api.registerDevice(device.info.target, settings);
      onSaved();
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  };

  return (
    <Dialog open onOpenChange={(_, d) => !d.open && onClose()}>
      <DialogSurface>
        <DialogBody>
          <DialogTitle>{existing ? t.edit : t.registerTitle}</DialogTitle>
          <DialogContent style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <Field label={t.name}>
              <Input value={name} onChange={(_, d) => setName(d.value)} />
            </Field>
            <Field label={t.kind}>
              <Dropdown value={kindLabel[kind]} selectedOptions={[kind]} onOptionSelect={(_, d) => setKind(d.optionValue as DeviceKind)}>
                {kinds.map((k) => (
                  <Option key={k} value={k}>{kindLabel[k]}</Option>
                ))}
              </Dropdown>
            </Field>
            <Field label={t.preset}>
              <Dropdown value={presetLabel[preset]} selectedOptions={[preset]} onOptionSelect={(_, d) => setPreset(d.optionValue as PresetName)}>
                {presets.map((p) => (
                  <Option key={p} value={p}>{presetLabel[p]}</Option>
                ))}
              </Dropdown>
            </Field>
            <Field label={t.musicDir}>
              {candidates === null ? (
                <Spinner size="tiny" />
              ) : (
                <RadioGroup value={choice} onChange={(_, d) => setChoice(d.value)}>
                  {candidates.map((c) => (
                    <Radio key={c.path || "__top"} value={c.path} label={`${c.path || t.topLevel} — ${t.songsFound(c.songs)}`} />
                  ))}
                  <Radio value="__other" label={t.otherFolder} />
                </RadioGroup>
              )}
              {choice === "__other" && (
                <Input value={other} placeholder={t.otherFolderHint} onChange={(_, d) => setOther(d.value)} style={{ marginTop: 6 }} />
              )}
            </Field>
            <Field label={t.infoEncoding} hint={t.infoEncodingHint}>
              <Dropdown
                value={infoEncodingLabel[infoEncoding]}
                selectedOptions={[infoEncoding]}
                onOptionSelect={(_, d) => setInfoEncoding(d.optionValue as InfoEncoding)}
              >
                {infoEncodings.map((e) => (
                  <Option key={e} value={e}>{infoEncodingLabel[e]}</Option>
                ))}
              </Dropdown>
            </Field>
            {error && <MessageBar intent="error"><MessageBarBody>{error}</MessageBarBody></MessageBar>}
          </DialogContent>
          <DialogActions>
            <Button onClick={onClose}>{t.cancel}</Button>
            <Button appearance="primary" disabled={saving || (choice === "__other" && !musicDir)} onClick={save}>
              {t.save}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

function SettingsDialog({ settings, onChange, onClose }: { settings: Settings; onChange: (s: Settings) => void; onClose: () => void }) {
  const pick = async () => {
    const f = await open({ multiple: false, directory: false, filters: [{ name: "ffmpeg", extensions: ["exe"] }] });
    if (typeof f === "string") onChange(await api.setFfmpeg(f));
  };
  return (
    <Dialog open onOpenChange={(_, d) => !d.open && onClose()}>
      <DialogSurface>
        <DialogBody>
          <DialogTitle>{t.settings}</DialogTitle>
          <DialogContent style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <Field label={t.ffmpeg}>
              <Caption1 style={{ wordBreak: "break-all" }}>{settings.ffmpeg ?? t.ffmpegAuto}</Caption1>
              <div style={{ display: "flex", gap: 8, marginTop: 6 }}>
                <Button size="small" onClick={pick}>{t.chooseFile}</Button>
                {settings.ffmpeg && (
                  <Button size="small" appearance="subtle" onClick={async () => onChange(await api.setFfmpeg(null))}>
                    {t.ffmpegAuto}
                  </Button>
                )}
              </div>
            </Field>
          </DialogContent>
          <DialogActions>
            <Button appearance="primary" onClick={onClose}>{t.close}</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
