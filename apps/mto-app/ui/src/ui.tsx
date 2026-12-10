// 画面の部品。見た目は styles.css の c-* と同じ名前で、デザイン案の「部品と文字の段」の板に合わせる。
import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { SYM } from "./symbols";
import { t } from "./text";
import { useRollIn, useSwivel } from "./motion";

export type IconName = keyof typeof SYM;

/** Material Symbols Sharp（weight 200）。色は文字色に従う。 */
/** 形の重心（線の濃さの中心）が枠の中心から上下にずれているアイコンと、そのずれ（大きさに対する割合、下が正）。
 *  文字と並べたとき重心がそろうよう、逆向きにずらす。回転させる印（progress_activity）は除く。 */
const MASS_OFFSET: Partial<Record<IconName, number>> = {
  category: 0.107, person: 0.072, eject: 0.067, music_note: 0.039, headphones: 0.038, check: 0.027,
  folder_off: 0.026, usb_off: 0.023, usb: 0.021, devices: 0.02, search: -0.042, piano: -0.035, refresh: -0.027, palette: -0.027, delete: -0.015,
};

export function Icon({ name, size = 20, label, className }: { name: IconName; size?: number; label?: string; className?: string }) {
  const off = MASS_OFFSET[name];
  return (
    <svg
      className={className ? `ms ${className}` : "ms"}
      width={size}
      height={size}
      style={off ? { transform: `translateY(${(-off * size).toFixed(2)}px)` } : undefined}
      viewBox="0 -960 960 960"
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    >
      <path d={SYM[name]} />
    </svg>
  );
}

/** 止まった虹（完了の丸に使う）。ページに一度だけ置く。 */
export function HoloDefs() {
  return (
    <svg width="0" height="0" style={{ position: "absolute" }} aria-hidden>
      <defs>
        <linearGradient id="mto-holo-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#E9EEF3" />
          <stop offset="0.3" stopColor="#7FD4F5" />
          <stop offset="0.65" stopColor="#A79BF3" />
          <stop offset="1" stopColor="#F39BCB" />
        </linearGradient>
      </defs>
    </svg>
  );
}

/** 状態のアイコン。完了は止まった虹、転送中は回る弧、待機中は薄い。 */
export function StateIcon({ state, size = 20 }: { state: "done" | "active" | "waiting" | "error"; size?: number }) {
  if (state === "done")
    return (
      <svg className="ms" width={size} height={size} viewBox="0 -960 960 960" aria-hidden style={{ fill: "url(#mto-holo-g)" }}>
        <path d={SYM.check_circle} />
      </svg>
    );
  if (state === "active") return <span style={{ color: "var(--silver-hi)" }}><Icon name="progress_activity" size={size} className="spin" /></span>;
  if (state === "error") return <span className="err"><Icon name="error" size={size} /></span>;
  return <span className="mute"><Icon name="pending" size={size} /></span>;
}

type BtnKind ="primary" | "secondary" | "text";

export function Button(props: {
  kind?: BtnKind;
  large?: boolean;
  icon?: IconName;
  iconSize?: number;
  disabled?: boolean;
  title?: string;
  className?: string;
  onClick?: () => void;
  children: ReactNode;
}) {
  const cls = ["c-btn", props.kind === "primary" && "primary", props.kind === "text" && "text", props.large && "large", props.className]
    .filter(Boolean)
    .join(" ");
  return (
    <button type="button" className={cls} disabled={props.disabled} title={props.title} onClick={props.onClick}>
      {props.icon && <Icon name={props.icon} size={props.iconSize ?? 18} />}
      {props.children}
    </button>
  );
}

/** アイコンだけのボタン。名前はツールチップと読み上げに使う。 */
export function IconButton(props: { icon: IconName; label: string; on?: boolean; disabled?: boolean; className?: string; onClick?: (e: React.MouseEvent) => void }) {
  return (
    <button
      type="button"
      className={["c-btn icon", props.on && "on", props.className].filter(Boolean).join(" ")}
      title={props.label}
      aria-label={props.label}
      aria-pressed={props.on}
      disabled={props.disabled}
      onClick={props.onClick}
    >
      <Icon name={props.icon} size={20} />
    </button>
  );
}

export function Switch(props: { checked: boolean; label?: string; stateText?: [string, string]; disabled?: boolean; onChange: (v: boolean) => void }) {
  return (
    <button
      type="button"
      role="switch"
      className="c-switch"
      aria-checked={props.checked}
      aria-label={props.label}
      disabled={props.disabled}
      onClick={() => props.onChange(!props.checked)}
    >
      <span className="trk" />
      {props.stateText && <span className="st">{props.checked ? props.stateText[0] : props.stateText[1]}</span>}
    </button>
  );
}

export function Check(props: { checked: boolean | "mixed"; disabled?: boolean; onChange: (v: boolean) => void; children?: ReactNode }) {
  return (
    <button
      type="button"
      role="checkbox"
      className="c-check"
      aria-checked={props.checked}
      disabled={props.disabled}
      onClick={() => props.onChange(props.checked !== true)}
    >
      <span className="box">
        {props.checked === true && <Icon name="check" size={14} />}
        {props.checked === "mixed" && <Icon name="remove" size={14} />}
      </span>
      {props.children}
    </button>
  );
}

export function Radio(props: { checked: boolean; sub?: ReactNode; disabled?: boolean; onSelect: () => void; children: ReactNode }) {
  return (
    // 押せるのは丸と名前まで。下の補足は範囲に入れない（「操作の決まり」の板）。
    <div className="c-radio-w">
      <button type="button" role="radio" className="c-radio" aria-checked={props.checked} disabled={props.disabled} onClick={props.onSelect}>
        <span className="dot" />
        <span>{props.children}</span>
      </button>
      {props.sub && <span className="opt-sub">{props.sub}</span>}
    </div>
  );
}

export function Seg<T extends string>(props: { value: T; options: [T, string][]; label?: string; onChange: (v: T) => void }) {
  return (
    <div className="c-seg" role="group" aria-label={props.label}>
      {props.options.map(([v, text]) => (
        <button key={v} type="button" aria-pressed={props.value === v} onClick={() => props.onChange(v)}>
          {text}
        </button>
      ))}
    </div>
  );
}

/** 外側を押す・Esc で閉じる。 */
function useDismiss(open: boolean, close: () => void, ref: React.RefObject<HTMLElement | null>) {
  useEffect(() => {
    if (!open) return;
    const down = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) close();
    };
    // Esc はメニューだけを閉じ、下のダイアログには届かせない。
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      close();
    };
    document.addEventListener("mousedown", down);
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("mousedown", down);
      document.removeEventListener("keydown", key, true);
    };
  }, [open, close, ref]);
}

/** プルダウン。押すと下にメニューを開く。幅は w1 / w2 / w3。 */
export function Select<T extends string>(props: {
  value: T;
  options: [T, string][];
  width?: "w1" | "w2" | "w3";
  /** 開いた一覧の幅（選ぶボタンより広くしたいとき）。 */
  menuWidth?: "w1" | "w2" | "w3";
  label?: string;
  title?: string;
  disabled?: boolean;
  /** 候補の右に出す補足（一致の度合いなど）。 */
  subs?: Partial<Record<T, string>>;
  onChange: (v: T) => void;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), ref);
  const current = props.options.find(([v]) => v === props.value)?.[1] ?? "";
  const w = props.width ?? "w2";
  return (
    <div ref={ref} style={{ position: "relative", display: "inline-block" }}>
      <button type="button" className={`c-select ${w}`} aria-haspopup="listbox" aria-expanded={open} aria-label={props.label} title={props.title} disabled={props.disabled} onClick={() => setOpen((o) => !o)}>
        <span>{current}</span>
        <Icon name={open ? "expand_less" : "expand_more"} size={20} />
      </button>
      {open && (
        <div className={`c-menu ${props.menuWidth ?? w}`} role="listbox" style={{ top: 36, left: 0 }}>
          {props.options.map(([v, text]) => (
            <button
              key={v}
              type="button"
              role="option"
              className="it"
              aria-selected={v === props.value}
              onClick={() => {
                props.onChange(v);
                setOpen(false);
              }}
            >
              {props.subs ? <span className="lb">{text}</span> : text}
              {props.subs?.[v] && <span className="kb">{props.subs[v]}</span>}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function Field(props: {
  value: string;
  placeholder?: string;
  label?: string;
  icon?: IconName;
  bare?: boolean;
  error?: boolean;
  width?: "w1" | "w2" | "w3";
  className?: string;
  type?: string;
  autoFocus?: boolean;
  /** Enter を押したとき（ダイアログの決定など）。 */
  onEnter?: () => void;
  onChange: (v: string) => void;
}) {
  const cls = ["c-field", props.bare && "bare", props.error && "err", props.width, props.className].filter(Boolean).join(" ");
  return (
    <label className={cls}>
      {props.icon && <Icon name={props.icon} size={20} />}
      <input
        type={props.type ?? "text"}
        value={props.value}
        placeholder={props.placeholder}
        aria-label={props.label ?? props.placeholder}
        autoFocus={props.autoFocus}
        onChange={(e) => props.onChange(e.target.value)}
        onKeyDown={props.onEnter ? (e) => e.key === "Enter" && !e.nativeEvent.isComposing && props.onEnter!() : undefined}
      />
    </label>
  );
}

/** 開閉（詳しい設定など）。 */
export function Disclosure(props: { label: string; children: ReactNode; defaultOpen?: boolean }) {
  const [open, setOpen] = useState(props.defaultOpen ?? false);
  const id = useId();
  return (
    <div className="v16">
      <button type="button" className="c-disc" aria-expanded={open} aria-controls={id} onClick={() => setOpen((o) => !o)}>
        <Icon name={open ? "expand_less" : "expand_more"} size={20} />
        {props.label}
      </button>
      {open && <div id={id}>{props.children}</div>}
    </div>
  );
}

/** ダイアログ。題、本文、下の段（左に文字ボタン、右にボタン）。外側を押す・Esc で閉じる。 */
export function Dialog(props: {
  title: ReactNode;
  sub?: ReactNode;
  head?: ReactNode;
  width?: number;
  foot?: ReactNode;
  busy?: boolean;
  onClose: () => void;
  children: ReactNode;
}) {
  const id = useId();
  const root = useRef<HTMLDivElement>(null);
  useSwivel(root, ".c-dialog");
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && !props.busy && props.onClose();
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  }, [props.busy, props.onClose]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div ref={root} className="c-backdrop" onMouseDown={(e) => e.target === e.currentTarget && !props.busy && props.onClose()}>
      <div className="c-dialog" role="dialog" aria-modal="true" aria-labelledby={id} style={props.width ? { width: `min(${props.width}px, calc(100vw - 48px))` } : undefined}>
        <div className="h8" style={{ justifyContent: "space-between", alignItems: "flex-start", gap: 24, paddingBottom: 8 }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <h2 id={id} className="t-title">{props.title}</h2>
            {props.sub && <span className="t-sub tnum">{props.sub}</span>}
          </div>
          {props.head}
        </div>
        {props.children}
        {props.foot && <div className="foot">{props.foot}</div>}
      </div>
    </div>
  );
}

/** 機器パネルのお知らせ。アイコン・1 行・補足。 */
export function Message(props: { icon?: IconName; error?: boolean; sub?: ReactNode; children: ReactNode }) {
  return (
    <div className="c-msg" role={props.error ? "alert" : undefined}>
      <div className="ln">
        <Icon name={props.icon ?? (props.error ? "error" : "check_circle")} size={20} className={props.error ? "err" : undefined} />
        <span className="t-body">{props.children}</span>
      </div>
      {props.sub && <span className="t-sub" style={{ paddingLeft: 28 }}>{props.sub}</span>}
    </div>
  );
}

/** 変わると下から差し込まれる数字（Motion の 7）。 */
export function RollNum(props: { className?: string; style?: React.CSSProperties; children: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  useRollIn(ref, props.children);
  return <span ref={ref} className={props.className} style={props.style}>{props.children}</span>;
}

/** 数と単位（単位は小さく）。 */
export function Num({ n, unit, hero }: { n: string; unit?: string; hero?: boolean }) {
  const num = useRef<HTMLSpanElement>(null);
  useRollIn(num, n);
  return (
    <span className="h8" style={{ alignItems: "baseline", gap: 4 }}>
      <span ref={num} className={hero ? "n-hero" : "tnum"} style={hero ? ({ "--em": Math.max(1, n.length * 0.6) } as React.CSSProperties) : undefined}>
        {n}
      </span>
      {unit && <span className="t-sub tnum">{unit}</span>}
    </span>
  );
}

/** 取り消せない操作の確認。画面の真ん中に重ねる。右上の × と外側で閉じる。 */
export function ConfirmPop(props: { icon: IconName; title: string; sub: string; action: string; busy: boolean; onConfirm: () => void; onClose: () => void }) {
  const id = useId();
  const root = useRef<HTMLDivElement>(null);
  useSwivel(root, ".c-pop");
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && !props.busy && props.onClose();
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  }, [props.busy, props.onClose]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div ref={root} className="c-backdrop" style={{ zIndex: 30 }} onMouseDown={(ev) => ev.target === ev.currentTarget && !props.busy && props.onClose()}>
      <section className="c-pop" role="alertdialog" aria-labelledby={id}>
        <div className="hd">
          <Icon name={props.icon} size={24} />
          <span id={id} className="t-head">{props.title}</span>
        </div>
        <span className="sub t-sub">{props.sub}</span>
        <div className="acts">
          <Button kind="primary" disabled={props.busy} onClick={props.onConfirm}>{props.action}</Button>
        </div>
        <span className="x"><IconButton icon="close" label={t.close} onClick={props.onClose} /></span>
      </section>
    </div>
  );
}

/**
 * 大きな題名（アルバム・CD の画面）のクラス。長い題名は文字を小さくして、2 行ほどに収める。
 * 幅は半角を 1、全角を 2 と数える。
 */
export function ttlClass(title: string): string {
  let w = 0;
  for (const ch of title) w += /[ -ɏ -⁯]/.test(ch) ? 1 : 2;
  return w <= 28 ? "ttl" : w <= 40 ? "ttl m" : w <= 52 ? "ttl s" : "ttl xs";
}

/**
 * スクロールする欄に付ける。スクロールバーは出さず、続きがある側の端を背景へフェードさせる（styles.css の .fade-y）。
 * 上に戻れるときは上の端、下に続きがあるときは下の端。
 */
export function useFade<T extends HTMLElement>(): (el: T | null) => void {
  const cleanup = useRef<(() => void) | null>(null);
  return useCallback((el: T | null) => {
    cleanup.current?.();
    cleanup.current = null;
    if (!el) return;
    el.classList.add("fade-y");
    const update = () => {
      el.classList.toggle("ft", el.scrollTop > 1);
      el.classList.toggle("fb", el.scrollTop + el.clientHeight < el.scrollHeight - 1);
    };
    update();
    el.addEventListener("scroll", update, { passive: true });
    // 欄そのものと中身の大きさのどちらが変わっても見直す。
    const ro = new ResizeObserver(update);
    const watch = () => {
      ro.disconnect();
      ro.observe(el);
      for (const c of Array.from(el.children)) ro.observe(c);
    };
    watch();
    const mo = new MutationObserver(() => {
      watch();
      update();
    });
    mo.observe(el, { childList: true, subtree: true });
    cleanup.current = () => {
      el.removeEventListener("scroll", update);
      ro.disconnect();
      mo.disconnect();
    };
  }, []);
}
