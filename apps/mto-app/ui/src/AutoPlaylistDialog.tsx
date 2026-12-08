// 自動プレイリストを作る／自動プレイリストの設定。左に項目、右に「今接続すると入る曲」の見本。
// 削除は確認してから（PC の曲は消えない。機器からは次回の同期で削除）。
import { useEffect, useState } from "react";
import { api, type AutoRule, type Mood, type PlaylistSummary, type PreviewView, type Refresh, type Tempo, type Vocals } from "./api";
import { count, duration, lengthText } from "./format";
import { Button, Check, Dialog, Field, Icon, IconButton, Message, Select, Switch } from "./ui";
import { t } from "./text";

const MOODS: Mood[] = ["calm", "bright", "energetic", "wistful", "focus", "sleep"];
const TEMPOS: Tempo[] = ["slow", "medium", "fast", "any"];
const VOCALS: Vocals[] = ["vocal", "instrumental", "any"];
const REFRESH: Refresh[] = ["on-connect", "daily", "manual"];
const MIN = 10;
const MAX = 100;
const STEP = 5;

type Kind = AutoRule["kind"];
const KINDS: Kind[] = ["random", "mood", "recent", "forgotten"];

function Slider({ value, label, onChange }: { value: number; label: string; onChange: (v: number) => void }) {
  const p = ((value - MIN) / (MAX - MIN)) * 100;
  return (
    <div className="c-slider w3">
      <span className="rail">
        <span className="fill" style={{ width: `${p}%` }} />
        <span className="knob" style={{ left: `${p}%` }} />
        <input type="range" min={MIN} max={MAX} step={STEP} value={value} aria-label={label} aria-valuetext={t.songsN(count(value))} onChange={(e) => onChange(Number(e.target.value))} />
      </span>
      <span className="val">{t.songsN(count(value))}</span>
    </div>
  );
}

export function AutoPlaylistDialog(props: {
  edit: PlaylistSummary | null;
  covers: Record<string, string | null>;
  onClose: () => void;
  onSaved: () => void;
}) {
  const e = props.edit;
  const r0 = e?.rule ?? { kind: "random" };
  const [name, setName] = useState(e?.name ?? "");
  const [kind, setKind] = useState<Kind>(r0.kind);
  const [moods, setMoods] = useState<Mood[]>(r0.kind === "mood" ? r0.moods : []);
  const [tempo, setTempo] = useState<Tempo>(r0.kind === "mood" ? r0.tempo : "any");
  const [vocals, setVocals] = useState<Vocals>(r0.kind === "mood" ? r0.vocals : "any");
  const [size, setSize] = useState(Math.min(MAX, Math.max(MIN, e?.size || 40)));
  const [refresh, setRefresh] = useState<Refresh>(e?.refresh ?? "on-connect");
  const [skip, setSkip] = useState(e?.exclude_previous ?? true);
  const [preview, setPreview] = useState<PreviewView | null>(null);
  const [seed, setSeed] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const rule: AutoRule =
    kind === "mood"
      ? { kind, moods, tempo, vocals }
      : kind === "forgotten"
        ? { kind, days: r0.kind === "forgotten" ? r0.days : 30 }
        : kind === "sync-added" && r0.kind === "sync-added"
          ? r0
          : kind === "recent"
            ? { kind }
            : { kind: "random" };
  const ruleKey = JSON.stringify(rule);

  // 見本は、項目を変えてから少し待って選び直す。
  useEffect(() => {
    let stop = false;
    const id = setTimeout(() => {
      api.playlistPreview(rule, size).then((v) => !stop && setPreview(v), (err) => !stop && setError(String(err)));
    }, 250);
    return () => {
      stop = true;
      clearTimeout(id);
    };
  }, [ruleKey, size, seed]); // eslint-disable-line react-hooks/exhaustive-deps

  const save = async () => {
    setBusy(true);
    setError(null);
    const s = { name: name.trim(), rule, size, refresh, excludePrevious: skip };
    try {
      if (e) await api.playlistUpdateAuto(e.id, s);
      else await api.playlistCreateAuto(s);
      props.onSaved();
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!e) return;
    setBusy(true);
    try {
      await api.playlistDelete(e.id);
      props.onSaved();
    } catch (err) {
      setError(String(err));
      setBusy(false);
      setConfirmDelete(false);
    }
  };

  const kinds = kind === "sync-added" ? [...KINDS, kind] : KINDS;
  const canSave = !busy && !!name.trim() && (kind !== "mood" || moods.length > 0);

  return (
    <>
      <Dialog
        title={e ? t.autoTitleEdit : t.autoTitleNew}
        width={1000}
        busy={busy}
        onClose={props.onClose}
        foot={
          <div className="ap-foot">
            <div>{e && <Button kind="text" onClick={() => setConfirmDelete(true)}>{t.deletePlaylist}</Button>}</div>
            <div className="ap-btns">
              <Button large onClick={props.onClose}>{t.cancel}</Button>
              <Button kind="primary" large disabled={!canSave} onClick={save}>{e ? t.save : t.create}</Button>
            </div>
          </div>
        }
      >
        <div className="ap-body">
          <div className="v24">
            <div className="ap-row">
              <span className="lb">{t.name}</span>
              <Field width="w3" value={name} label={t.name} onChange={setName} />
            </div>
            <div className="ap-row">
              <span className="lb">{t.pickBy}</span>
              <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <Select<Kind> width="w3" value={kind} label={t.pickBy} onChange={setKind} options={kinds.map((k) => [k, t.ruleLabel[k]])} />
                <span className="t-sub">{t.ruleSub[kind]}</span>
              </div>
            </div>
            {kind === "mood" && (
              <>
                <div className="ap-row">
                  <span className="lb">{t.mood}</span>
                  <div className="ap-checks" role="group" aria-label={t.mood}>
                    {MOODS.map((m) => (
                      <Check key={m} checked={moods.includes(m)} onChange={(on) => setMoods((cur) => (on ? [...cur, m] : cur.filter((x) => x !== m)))}>
                        {t.moodLabel[m]}
                      </Check>
                    ))}
                  </div>
                </div>
                <div className="ap-row">
                  <span className="lb">{t.tempo}</span>
                  <Select<Tempo> width="w2" value={tempo} label={t.tempo} onChange={setTempo} options={TEMPOS.map((v) => [v, t.tempoLabel[v]])} />
                </div>
                <div className="ap-row">
                  <span className="lb">{t.vocals}</span>
                  <Select<Vocals> width="w2" value={vocals} label={t.vocals} onChange={setVocals} options={VOCALS.map((v) => [v, t.vocalsLabel[v]])} />
                </div>
              </>
            )}
            <div className="ap-row">
              <span className="lb">{t.length}</span>
              <Slider value={size} label={t.length} onChange={setSize} />
            </div>
            <div className="ap-row">
              <span className="lb">{t.refresh}</span>
              <Select<Refresh> width="w3" value={refresh} label={t.refresh} onChange={setRefresh} options={REFRESH.map((v) => [v, t.refreshLabel[v]])} />
            </div>
            <div className="ap-row">
              <span className="lb">{t.skipLastPicks}</span>
              <Switch checked={skip} label={t.skipLastPicks} onChange={setSkip} />
            </div>
          </div>

          <aside className="pv" aria-label={t.previewHead}>
            <div className="h8" style={{ justifyContent: "space-between" }}>
              <div style={{ display: "flex", flexDirection: "column" }}>
                <span className="t-head">{t.previewHead}</span>
                {preview && <span className="t-sub tnum">{t.songsLength(count(preview.tracks), lengthText(preview.duration_ms))}</span>}
              </div>
              <IconButton icon="refresh" label={t.refreshNow} onClick={() => setSeed((s) => s + 1)} />
            </div>
            <div className="pv-list">
              {preview?.songs.map((s) => {
                const url = props.covers[s.album_key];
                return (
                  <div key={s.id} className="pv-row">
                    <i style={url ? { backgroundImage: `url(${url})` } : undefined} />
                    <span style={{ minWidth: 0 }}>
                      <span className="tt" title={s.title}>{s.title}</span>
                      <span className="ar" title={s.artist}>{s.artist}</span>
                    </span>
                    <span className="t-sub tnum">{duration(s.duration_ms / 1000)}</span>
                  </div>
                );
              })}
            </div>
          </aside>
        </div>
        {error && <Message error>{error}</Message>}
      </Dialog>

      {confirmDelete && e && (
        <div className="c-backdrop" style={{ zIndex: 30 }} onMouseDown={(ev) => ev.target === ev.currentTarget && !busy && setConfirmDelete(false)}>
          <section className="c-pop" role="alertdialog" aria-labelledby="del-title">
            <div className="hd">
              <Icon name="delete" size={24} />
              <span id="del-title" className="t-head">{t.deleteConfirm(e.name)}</span>
            </div>
            <span className="sub t-sub">{t.deleteConfirmSub}</span>
            <div className="acts">
              <Button kind="primary" disabled={busy} onClick={remove}>{t.deleteBtn}</Button>
            </div>
            <span className="x"><IconButton icon="close" label={t.close} onClick={() => setConfirmDelete(false)} /></span>
          </section>
        </div>
      )}
    </>
  );
}
