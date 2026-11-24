// アイコン。形は Google の Material Symbols（Outlined・細め weight 200）を使う（symbols.ts）。
// 状態は色ではなく形で見分ける。完了の丸だけ止まった虹で塗る。
import { SYM } from "./symbols";

type Name = keyof typeof SYM;
type P = { size?: number; color?: string; label?: string };

function Symbol({ name, size = 20, color = "#A7ABB3", label, className }: { name: Name; size?: number; color?: string; label?: string; className?: string }) {
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 -960 960 960"
      fill={color}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      style={{ flexShrink: 0 }}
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

export const IconDone = ({ size = 22, label }: P) => <Symbol name="check_circle" size={size} color="url(#mto-holo-g)" label={label} />;
export const IconSending = ({ size = 22, label }: P) => <Symbol name="progress_activity" size={size} color="#E8EBEF" label={label} className="spin" />;
export const IconWaiting = ({ size = 22, label }: P) => <Symbol name="pending" size={size} color="#8A8E96" label={label} />;
export const IconError = ({ size = 20, label }: P) => <Symbol name="error" size={size} color="#E5534B" label={label} />;
export const IconCheck = ({ size = 18, color = "#E8EBEF", label }: P) => <Symbol name="check" size={size} color={color} label={label} />;
export const IconPlus = ({ size = 18, color = "#E8EBEF", label }: P) => <Symbol name="add" size={size} color={color} label={label} />;
export const IconMinus = ({ size = 18, color = "#E8EBEF", label }: P) => <Symbol name="remove" size={size} color={color} label={label} />;
export const IconSearch = () => <Symbol name="search" size={18} />;
export const IconGear = () => <Symbol name="settings" size={18} />;
export const IconRefresh = () => <Symbol name="refresh" size={18} />;

/** 接続中は塗りの点、未接続は線の点、同期中は回る弧。 */
export function ConnDot({ state, label }: { state: "on" | "off" | "syncing"; label: string }) {
  if (state === "syncing") return <IconSending size={14} label={label} />;
  return (
    <svg width="8" height="8" viewBox="0 0 8 8" role="img" aria-label={label}>
      {state === "on" ? <circle cx="4" cy="4" r="3.5" fill="#E8EBEF" /> : <circle cx="4" cy="4" r="3" fill="none" stroke="#8A8E96" strokeWidth="1" />}
    </svg>
  );
}
