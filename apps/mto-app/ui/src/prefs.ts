// 画面だけの好み（言語と動き）。文言を読み込む前に決める必要があるので、設定ファイルではなく localStorage に置く。
export type LangPref = "ja" | "en" | "system";
export type MotionPref = "system" | "full" | "reduced";

const LANG_KEY = "mto.lang";
const MOTION_KEY = "mto.motion";

export function langPref(): LangPref {
  const v = localStorage.getItem(LANG_KEY);
  return v === "ja" || v === "en" ? v : "system";
}

/** 言語を変えると、文言を読み直すために画面を読み込み直す。 */
export function setLangPref(v: LangPref) {
  if (v === langPref()) return;
  if (v === "system") localStorage.removeItem(LANG_KEY);
  else localStorage.setItem(LANG_KEY, v);
  location.reload();
}

export function motionPref(): MotionPref {
  const v = localStorage.getItem(MOTION_KEY);
  return v === "full" || v === "reduced" ? v : "system";
}

/** 動きを減らすか。Windows に合わせるときは、Windows の「アニメーション効果」に従う。 */
export function reducedMotion(): boolean {
  const p = motionPref();
  if (p === "system") return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  return p === "reduced";
}

export function applyMotion() {
  document.documentElement.dataset.motion = motionPref();
}

export function setMotionPref(v: MotionPref) {
  if (v === "system") localStorage.removeItem(MOTION_KEY);
  else localStorage.setItem(MOTION_KEY, v);
  applyMotion();
}
