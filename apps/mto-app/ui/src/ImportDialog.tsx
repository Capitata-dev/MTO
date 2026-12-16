// 機器にあって PC にないアルバムを、PC のライブラリに取り込むダイアログ。
import { useState } from "react";
import type { DeviceOnlyAlbum } from "./api";
import { bytesText, count } from "./format";
import { Button, Check, Dialog, Message } from "./ui";
import { t } from "./text";

export function ImportDialog(props: {
  albums: DeviceOnlyAlbum[];
  /** 最初に選んでおくアルバム（右クリックしたものなど）。空ならすべて。 */
  picked: string[];
  library: string | null;
  onImport: (keys: string[]) => Promise<void>;
  onClose: () => void;
}) {
  const [sel, setSel] = useState<Set<string>>(() => new Set(props.picked.length ? props.picked : props.albums.map((a) => a.key)));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const chosen = props.albums.filter((a) => sel.has(a.key));
  const bytes = chosen.reduce((n, a) => n + a.bytes, 0);
  const all = sel.size === props.albums.length ? true : sel.size === 0 ? false : "mixed";
  const flip = (k: string, on: boolean) => setSel((s) => {
    const n = new Set(s);
    if (on) n.add(k);
    else n.delete(k);
    return n;
  });

  return (
    <Dialog
      title={t.importTitle}
      sub={props.library ?? undefined}
      width={640}
      busy={busy}
      onClose={props.onClose}
      foot={
        <>
          <span className="t-sub tnum">{t.importValue(count(chosen.length), bytesText(bytes))}</span>
          <div className="h8">
            <Button large className="w1" disabled={busy} onClick={props.onClose}>{t.cancel}</Button>
            <Button
              kind="primary"
              large
              className="w1"
              disabled={busy || chosen.length === 0}
              onClick={async () => {
                setBusy(true);
                setError(null);
                try {
                  await props.onImport(chosen.map((a) => a.key));
                } catch (e) {
                  setError(String(e));
                  setBusy(false);
                }
              }}
            >
              {t.importBtn}
            </Button>
          </div>
        </>
      }
    >
      <span className="t-sub">{t.importSub}</span>
      <div className="imls">
        <Check checked={all} disabled={busy} onChange={(v) => setSel(new Set(v ? props.albums.map((a) => a.key) : []))}>
          {t.selectAll}
        </Check>
        {props.albums.map((a) => (
          <Check key={a.key} className="imc" checked={sel.has(a.key)} disabled={busy} onChange={(v) => flip(a.key, v)}>
            <span className="imr">
              <i style={a.cover ? { backgroundImage: `url(${a.cover})` } : undefined} />
              <span className="t" title={a.title}>{a.title}</span>
              <span className="a" title={a.artist}>{a.artist}</span>
              <span className="f tnum">{a.converted ? `${a.format} · ${t.converted}` : a.format}</span>
              <span className="s tnum">{t.songsN(count(a.songs))} · {bytesText(a.bytes)}</span>
            </span>
          </Check>
        ))}
      </div>
      {chosen.some((a) => a.converted) && <span className="t-sub">{t.convertedNote}</span>}
      {error && <Message error>{error}</Message>}
    </Dialog>
  );
}
