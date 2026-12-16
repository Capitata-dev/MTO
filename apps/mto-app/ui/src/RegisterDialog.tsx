// 機器の登録（新しい機器）と、機器の設定（登録済みの機器）。同じ画面で、下のボタンだけが変わる。
// 同期の対象は「ドラッグして入れたアルバム」か「すべてのアルバム」。新しい機器はドラッグしたアルバムだけで、空から始まる。
import { useEffect, useState } from "react";
import { api, type DeviceKind, type DeviceSettings, type DeviceView, type FolderLayout, type InfoEncoding, type MusicDirCandidate, type OnConnect, type PresetName, type Scope } from "./api";
import { bytesText, count } from "./format";
import { Button, Dialog, Disclosure, Field, Message, Radio, Select } from "./ui";
import { folderLayoutExample, folderLayoutLabel, infoEncodingLabel, kindLabel, onConnectLabel, presetLabel, scopeLabel, t } from "./text";

const KINDS: DeviceKind[] = ["android", "dap", "dap-dsd", "mp3-player"];
const PRESETS: PresetName[] = ["original", "flac", "mp3", "opus"];
const ENCODINGS: InfoEncoding[] = ["utf8", "shift-jis", "source", "none"];
const ON_CONNECT: OnConnect[] = ["nothing", "show", "auto"];
const LAYOUTS: FolderLayout[] = ["artist-album", "album", "flat", "same-as-library"];
const SCOPES: Scope["kind"][] = ["albums", "all"];

/**
 * 保存する同期の対象。種類が変わらなければ今のまま。
 * 「すべて」から「ドラッグしたアルバム」に戻すときは、機器にもう入っているアルバムを残す（空にすると次の同期で全部消える）。
 */
function nextScope(cur: Scope | undefined, kind: Scope["kind"], onDevice: string[]): Scope {
  if (cur && cur.kind === kind) return cur;
  return kind === "all" ? { kind: "all" } : { kind: "albums", albums: onDevice };
}

export function RegisterDialog(props: {
  device: DeviceView;
  mode: "new" | "edit";
  onClose: () => void;
  /** MTP でつないだ Android の「MTO Link を入れる…」。送り先（target）を渡す。 */
  onGetLink?: (target: string) => void;
  onIgnore: (stableId: string, name: string) => void;
  onSaved: (id: string | null) => void;
}) {
  const { device, mode } = props;
  const existing = device.settings;
  const [name, setName] = useState(existing?.name ?? device.info?.device_name ?? "");
  const [kind, setKind] = useState<DeviceKind>(existing?.kind ?? (device.info?.transport === "mtp" || device.info?.transport === "aoa" ? "android" : "dap"));
  const [preset, setPreset] = useState<PresetName>(existing?.preset ?? "original");
  const [onConnect, setOnConnect] = useState<OnConnect>(existing?.on_connect ?? "show");
  const [layout, setLayout] = useState<FolderLayout>(existing?.layout ?? "artist-album");
  const [infoEncoding, setInfoEncoding] = useState<InfoEncoding>(existing?.info_encoding ?? "utf8");
  // ふだんはドラッグしたアルバムだけを送る。すべてを送るのはここで選んだときだけ。
  const [scopeKind, setScopeKind] = useState<Scope["kind"]>(existing?.scope.kind ?? "albums");
  // 音楽の上限（GB、小数も可）。空なら上限なし。
  const [limit, setLimit] = useState<string>(existing?.max_bytes ? String(Math.round((existing.max_bytes / GB) * 10) / 10) : "");
  const [candidates, setCandidates] = useState<MusicDirCandidate[]>([]);
  const [folder, setFolder] = useState(existing?.music_dir ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // 機器の中で曲が見つかったフォルダー。新しい機器では、いちばん合いそうなものを最初から入れておく。
  useEffect(() => {
    if (!device.connected || !device.info) return;
    api.musicDirs(device.info.target).then(
      (c) => {
        setCandidates(c);
        if (!existing) {
          const best = c.find((x) => x.preferred) ?? c[0];
          if (best) setFolder(best.path);
        }
      },
      (e) => setError(String(e)),
    );
  }, [device, existing]);

  const musicDir = folder.trim().replace(/\\/g, "/").replace(/^\/+|\/+$/g, "");

  const save = async () => {
    setBusy(true);
    setError(null);
    const settings: DeviceSettings = {
      name: name.trim() || device.info?.device_name || "",
      kind,
      preset,
      music_dir: musicDir,
      info_encoding: infoEncoding,
      layout,
      scope: nextScope(existing?.scope, scopeKind, existing?.last_seen?.synced_albums ?? []),
      on_connect: onConnect,
      last_sync: existing?.last_sync ?? null,
      last_seen: existing?.last_seen ?? null,
      max_bytes: limitBytes(limit),
    };
    try {
      if (mode === "edit" && device.id) {
        await api.updateDevice(device.id, settings);
        props.onSaved(device.id);
      } else if (device.info) {
        props.onSaved(await api.registerDevice(device.info.target, settings));
      }
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };

  const limitBad = limit.trim() !== "" && limitBytes(limit) === null;
  const info = device.info;
  const total = info?.total_bytes ?? existing?.last_seen?.total_bytes ?? 0;
  const sub = [info?.device_name, info?.storage_name, total > 0 ? bytesText(total) : null].filter(Boolean).join(" · ");
  const found = candidates.filter((c) => c.songs > 0).map((c): [string, string] => [c.path || t.topLevel, t.songsN(count(c.songs))]);

  return (
    <Dialog
      title={mode === "new" ? t.setUpNew : t.deviceSettings}
      sub={sub}
      width={1200}
      busy={busy}
      onClose={props.onClose}
      foot={
        <>
          {mode === "new" && info ? <Button kind="text" onClick={() => props.onIgnore(info.stable_id, info.device_name)}>{t.dontSetUp}</Button> : <span />}
          <div className="h8">
            <Button large className="w1" onClick={props.onClose}>{mode === "new" ? t.notNow : t.cancel}</Button>
            <Button kind="primary" large className="w1" disabled={busy || !name.trim() || limitBad} onClick={save}>{mode === "new" ? t.setUpDone : t.save}</Button>
          </div>
        </>
      }
    >
      {mode === "new" && info?.transport === "mtp" && kind === "android" && props.onGetLink && (
        <div className="lkbox">
          <span className="t-sub">{t.linkWhy}</span>
          <Button onClick={() => props.onGetLink?.(info.target)}>{t.linkGet}</Button>
        </div>
      )}
      <div className="cols2">
        <div>
          <div className="f">
            <span className="k">{t.name}</span>
            <Field width="w2" value={name} label={t.name} onChange={setName} />
          </div>
          <div className="f">
            <span className="k">{t.deviceType}</span>
            <span className="v16" style={{ gap: 6 }}>
              <Select<DeviceKind> width="w2" value={kind} label={t.deviceType} onChange={setKind} options={KINDS.map((k) => [k, kindLabel[k][0]])} />
              <span className="t-sub mute">{kindLabel[kind][1]}</span>
            </span>
          </div>
          <div className="f">
            <span className="k">{t.saveTo}</span>
            <span className="v16" style={{ gap: 6 }}>
              <Field width="w2" icon="folder" value={folder} label={t.saveTo} placeholder={t.topLevel} onChange={setFolder} />
              {found.length > 0 && <span className="t-sub mute">{t.foldersWithSongs(found)}</span>}
            </span>
          </div>
          <div className="f">
            <span className="k">{t.folderLayout}</span>
            <span className="v16" style={{ gap: 6 }}>
              <Select<FolderLayout> width="w2" value={layout} label={t.folderLayout} onChange={setLayout} options={LAYOUTS.map((l) => [l, folderLayoutLabel[l]])} />
              <span className="t-sub mute">{t.layoutExample(folderLayoutExample[layout])}</span>
            </span>
          </div>
          <div className="f brk">
            <span className="k">{t.syncWhat}</span>
            <Select<Scope["kind"]> width="w2" value={scopeKind} label={t.syncWhat} onChange={setScopeKind} options={SCOPES.map((s) => [s, scopeLabel[s]])} />
          </div>
          <div className="f">
            <span className="k">{t.whenConnected}</span>
            <Select<OnConnect> width="w2" value={onConnect} label={t.whenConnected} onChange={setOnConnect} options={ON_CONNECT.map((o) => [o, onConnectLabel[o]])} />
          </div>
          <div className="f">
            <span />
            <Disclosure label={t.advanced}>
              <div className="v16" style={{ gap: 6 }}>
                <span className="t-sub">{t.musicLimit}</span>
                <span className="h8">
                  <Field width="w1" value={limit} label={t.musicLimit} placeholder={t.noLimit} error={limitBad} onChange={setLimit} />
                  <span>GB</span>
                </span>
                <span className="t-sub">{t.wavEncoding}</span>
                <Select<InfoEncoding> width="w2" value={infoEncoding} label={t.wavEncoding} onChange={setInfoEncoding} options={ENCODINGS.map((e) => [e, infoEncodingLabel[e]])} />
                <span className="t-sub">{t.wavEncodingSub}</span>
              </div>
            </Disclosure>
          </div>
        </div>
        <div>
          <div className="f">
            <span className="k">{t.quality}</span>
            <div className="opts" role="radiogroup" aria-label={t.quality}>
              {PRESETS.map((p) => (
                <Radio key={p} checked={preset === p} sub={preset === p ? presetLabel[p][1] : undefined} onSelect={() => setPreset(p)}>
                  {presetLabel[p][0]}
                </Radio>
              ))}
            </div>
          </div>
        </div>
      </div>
      {error && <Message error>{error}</Message>}
    </Dialog>
  );
}

const GB = 1024 ** 3;

/** 入力された上限（GB）をバイトにする。空や 0 以下、数でないものは null。 */
function limitBytes(v: string): number | null {
  const n = Number(v.trim().replace(/[０-９．]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0)));
  return v.trim() !== "" && Number.isFinite(n) && n > 0 ? Math.round(n * GB) : null;
}
