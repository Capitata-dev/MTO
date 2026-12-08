// 右クリックメニュー。デザイン案の「右クリックメニュー」の板に合わせる。
// 左にアイコン、右にショートカットか ›。区切りは線でなく 8 px の間。
// 外側を押す・Esc・スクロール・ウィンドウの大きさを変えると閉じる。上下の矢印で項目を移る。
import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { Icon, type IconName } from "./ui";

export interface MenuCheck {
  label: string;
  checked: boolean;
  disabled?: boolean;
  onToggle: () => void;
}

export type MenuItem =
  | "gap"
  | {
      icon: IconName;
      label: string;
      kb?: string;
      disabled?: boolean;
      onClick?: () => void;
      /** 右に › を出し、チェックボックスの並びを開く。 */
      checks?: MenuCheck[];
      /** チェックボックスの並びの下に、間をあけて置く項目（「新しいプレイリスト…」など）。 */
      subAction?: { icon: IconName; label: string; onClick: () => void };
    };

export interface MenuState {
  x: number;
  y: number;
  items: MenuItem[];
}

/** 右クリック（またはメニューキー）の位置。キーボードで開いたときは要素の左下。 */
export function menuPoint(e: ReactMouseEvent): { x: number; y: number } {
  if (e.clientX === 0 && e.clientY === 0) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return { x: r.left + 8, y: r.bottom };
  }
  return { x: e.clientX, y: e.clientY };
}

export function ContextMenu({ menu, onClose }: { menu: MenuState; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ left: menu.x, top: menu.y });
  const [openSub, setOpenSub] = useState<number | null>(null);

  // 画面の外にはみ出さないよう、開いてから位置を直す。
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    setPos({
      left: Math.max(4, Math.min(menu.x, window.innerWidth - r.width - 4)),
      top: Math.max(4, Math.min(menu.y, window.innerHeight - r.height - 4)),
    });
    el.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
  }, [menu]);

  useEffect(() => {
    const down = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const all = [...(ref.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
        const i = all.indexOf(document.activeElement as HTMLButtonElement);
        const next = e.key === "ArrowDown" ? (i + 1) % all.length : (i - 1 + all.length) % all.length;
        all[next]?.focus();
      }
    };
    document.addEventListener("mousedown", down);
    document.addEventListener("keydown", key, true);
    window.addEventListener("blur", onClose);
    window.addEventListener("resize", onClose);
    document.addEventListener("scroll", onClose, true);
    return () => {
      document.removeEventListener("mousedown", down);
      document.removeEventListener("keydown", key, true);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
      document.removeEventListener("scroll", onClose, true);
    };
  }, [onClose]);

  return (
    <div ref={ref} className="c-menu ctx" role="menu" style={{ position: "fixed", left: pos.left, top: pos.top }} onContextMenu={(e) => e.preventDefault()}>
      {menu.items.map((it, i) =>
        it === "gap" ? (
          <span key={i} className="gap" role="separator" />
        ) : (
          <div key={i} style={{ position: "relative" }} onMouseEnter={() => setOpenSub(it.checks ? i : null)}>
            <button
              type="button"
              className="it"
              role="menuitem"
              aria-haspopup={it.checks ? "menu" : undefined}
              aria-expanded={it.checks ? openSub === i : undefined}
              disabled={it.disabled}
              onClick={() => {
                if (it.checks) {
                  // ポインターを載せた時点で開いているので、押しても閉じない（開くだけ）。
                  setOpenSub(i);
                  return;
                }
                onClose();
                it.onClick?.();
              }}
              onKeyDown={(e) => {
                if (it.checks && e.key === "ArrowRight") setOpenSub(i);
              }}
            >
              <Icon name={it.icon} size={18} />
              <span className="lb">{it.label}</span>
              {it.checks ? <Icon name="chevron_right" size={18} className="sub" /> : it.kb ? <span className="kb">{it.kb}</span> : null}
            </button>
            {it.checks && openSub === i && (
              <div className="c-menu ctx subm" role="menu" aria-label={it.label}>
                {it.checks.map((c) => (
                  <button
                    key={c.label}
                    type="button"
                    className="it"
                    role="menuitemcheckbox"
                    aria-checked={c.checked}
                    disabled={c.disabled}
                    onClick={c.onToggle}
                  >
                    <span className={c.checked ? "c-check on" : "c-check"}>
                      <span className="box">{c.checked && <Icon name="check" size={14} />}</span>
                    </span>
                    <span className="lb">{c.label}</span>
                  </button>
                ))}
                {it.subAction && (
                  <>
                    {it.checks.length > 0 && <span className="gap" role="separator" />}
                    <button
                      type="button"
                      className="it"
                      role="menuitem"
                      onClick={() => {
                        onClose();
                        it.subAction!.onClick();
                      }}
                    >
                      <Icon name={it.subAction.icon} size={18} />
                      <span className="lb">{it.subAction.label}</span>
                    </button>
                  </>
                )}
              </div>
            )}
          </div>
        ),
      )}
    </div>
  );
}
