import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import { onFileDrop } from "./host";
import { t } from "./text";
import { Icon } from "./ui";

/** エクスプローラーから曲やフォルダーを重ねたときの受け皿。落とすとライブラリにコピーし、読み直す。
 *  足した曲はホームの「新しい曲」に出るので、ここでは結果を言わない（足せなかったときだけ言う）。 */
export function DropZone({ enabled, onAdded }: { enabled: boolean; onAdded: () => void }) {
  const [state, setState] = useState<"off" | "over" | "busy" | { note: string }>("off");
  const on = useRef(enabled);
  on.current = enabled;
  const added = useRef(onAdded);
  added.current = onAdded;

  useEffect(() => {
    let hide = 0;
    const un = onFileDrop(async (e) => {
      if (!on.current) return;
      if (e.type === "over") setState((s) => (s === "busy" ? s : "over"));
      else if (e.type === "leave") setState((s) => (s === "over" ? "off" : s));
      else {
        setState("busy");
        try {
          const r = await api.importDropped(e.paths);
          if (r.added > 0) {
            setState("off");
            added.current();
            return;
          }
          setState({ note: r.already > 0 ? t.dropAlready : t.dropNothing });
        } catch (err) {
          setState({ note: `${t.dropFailed}：${String(err)}` });
        }
        window.clearTimeout(hide);
        hide = window.setTimeout(() => setState("off"), 2400);
      }
    });
    return () => {
      window.clearTimeout(hide);
      void un.then((f) => f());
    };
  }, []);

  if (state === "off") return null;
  const text = state === "over" ? t.dropToAdd : state === "busy" ? t.dropAdding : state.note;
  return (
    <div className={`dropzone${state === "over" ? " on" : ""}`} role="status" aria-live="polite">
      <div className="dz">
        <Icon name={state === "busy" ? "sync" : "library_add"} size={40} />
        <span>{text}</span>
      </div>
    </div>
  );
}
