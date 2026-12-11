// 画面の右下に重ねて出す通知（CD の取り込み画面を離れているあいだの様子）。
// 機器をつないだときと同期の通知は出さない（右半分がつないだ機器を出し、同期の様子もそこに出るため）。
// 上端の線は、進み具合（光る線）・完了（虹色）・止まった（赤）。
import { useEffect, useRef } from "react";
import { useSwivel } from "./motion";
import type { CdStatus } from "./CdImport";
import { count } from "./format";
import { Button, Icon, IconButton, StateIcon } from "./ui";
import { t } from "./text";

export type Pop =
  /** CD の取り込み画面を離れているあいだの様子。中身は cd から読む。 */
  | { kind: "cd"; key: string }
  /** 画面を離れているあいだに 1 枚取り込み終えた（8 秒で閉じる）。 */
  | { kind: "cd-done"; key: string; title: string | null; tracks: number; review: boolean };

const DONE_SECONDS = 8;

export function Pops(props: {
  pops: Pop[];
  onDismiss: (key: string) => void;
  cd: CdStatus | null;
  onOpenCd: () => void;
  onCancelCd: () => void;
  onFinishCd: () => void;
  onReviewCd: () => void;
}) {
  if (props.pops.length === 0) return null;
  return (
    <div className="pops">
      {props.pops.map((p) => (
        <PopView key={`${p.kind}:${p.key}`} pop={p} {...props} />
      ))}
    </div>
  );
}

function PopView({ pop, onDismiss, cd, onOpenCd, onCancelCd, onFinishCd, onReviewCd }: Parameters<typeof Pops>[0] & { pop: Pop }) {
  const dismiss = () => onDismiss(pop.key);
  const ref = useRef<HTMLElement>(null);
  useSwivel(ref);

  // 完了の通知は、しばらくしたら自分で閉じる。
  useEffect(() => {
    if (pop.kind !== "cd-done") return;
    const h = window.setTimeout(dismiss, DONE_SECONDS * 1000);
    return () => window.clearTimeout(h);
  }, [pop.kind, pop.key]); // eslint-disable-line react-hooks/exhaustive-deps

  switch (pop.kind) {
    case "cd": {
      if (!cd) return null;
      if (cd.kind === "paused") {
        const head = t.cantReadTrack(String(cd.track));
        return (
          <section ref={ref} role="alertdialog" aria-label={head} className="c-pop ng">
            <div className="hd">
              <StateIcon state="error" size={24} />
              <span className="t-head">{head}</span>
            </div>
            <div className="acts">
              <Button kind="primary" onClick={onOpenCd}>{t.cdOpen}</Button>
            </div>
            <Close label={t.close} onClick={dismiss} />
          </section>
        );
      }
      if (cd.kind === "waiting") {
        return (
          <section ref={ref} role="status" aria-label={t.insertNextCd} className="c-pop">
            <div className="hd">
              <Icon name="album" size={24} />
              <span className="t-head">{t.insertNextCd}</span>
            </div>
            <div className="acts">
              <Button onClick={onOpenCd}>{t.cdOpen}</Button>
              <Button onClick={onFinishCd}>{t.finishBatch}</Button>
            </div>
            <Close label={t.close} onClick={dismiss} />
          </section>
        );
      }
      const head = t.cdImportingPop(cd.title);
      const sub = [`${cd.pct}%`, t.cdProgress(count(cd.done), count(cd.total)), cd.minLeft !== null ? t.minsLeft(String(cd.minLeft)) : null].filter(Boolean).join(" · ");
      return (
        <section ref={ref} role="status" aria-label={head} className="c-pop">
          <div className="edge mto-holo" style={{ width: `${cd.pct}%` }} />
          <div className="hd">
            <Icon name="input" size={24} />
            <span className="t-head">{head}</span>
          </div>
          <span className="sub t-sub tnum">{sub}</span>
          <div className="acts">
            <Button onClick={onOpenCd}>{t.cdOpen}</Button>
            <Button disabled={cd.canceling} onClick={onCancelCd}>{cd.canceling ? t.cancelingSync : t.abort}</Button>
          </div>
          <Close label={t.hideKeepImporting} onClick={dismiss} />
        </section>
      );
    }
    case "cd-done": {
      const head = t.cdImportedPop(pop.title);
      return (
        <section ref={ref} role="status" aria-label={head} className="c-pop ok">
          <div className="hd">
            <StateIcon state="done" size={24} />
            <span className="t-head">{head}</span>
          </div>
          <span className="sub t-sub tnum">
            {pop.review && <><span className="mk" />{t.needsReview} · </>}
            {t.cdSongs(pop.tracks)}
          </span>
          {pop.review && (
            <div className="acts">
              <Button kind="text" onClick={() => { onReviewCd(); dismiss(); }}>{t.ntCheck}</Button>
            </div>
          )}
          <Close label={t.close} onClick={dismiss} />
        </section>
      );
    }
  }
}

function Close({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <span className="x">
      <IconButton icon="close" label={label} onClick={onClick} />
    </span>
  );
}
