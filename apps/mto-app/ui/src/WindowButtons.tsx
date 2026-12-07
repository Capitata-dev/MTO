// 上のバーの右端の、最小化・最大化（最大化中は元に戻す）・閉じる。
// ウィンドウに Windows の枠をつけていないので、上のバーがその代わりをする。
import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Icon } from "./ui";
import { t } from "./text";

export function WindowButtons() {
  const win = getCurrentWindow();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    let un: (() => void) | undefined;
    let alive = true;
    const check = () => void win.isMaximized().then((m) => alive && setMaximized(m));
    check();
    void win.onResized(check).then((f) => {
      if (alive) un = f;
      else f();
    });
    return () => {
      alive = false;
      un?.();
    };
  }, [win]);

  const maxLabel = maximized ? t.restore : t.maximize;
  return (
    <span className="c-win" role="group" aria-label={t.windowGroup}>
      <button type="button" aria-label={t.minimize} title={t.minimize} onClick={() => void win.minimize()}>
        <Icon name="remove" size={18} />
      </button>
      <button type="button" aria-label={maxLabel} title={maxLabel} onClick={() => void win.toggleMaximize()}>
        <Icon name={maximized ? "filter_none" : "crop_square"} size={14} />
      </button>
      <button type="button" className="x" aria-label={t.close} title={t.close} onClick={() => void win.close()}>
        <Icon name="close" size={18} />
      </button>
    </span>
  );
}
