// 機器をつないだときの通知。画面の右下に重ねて出す。
// 機器ごとの「接続したとき」の設定で出し分ける。「自動で同期」の機器を除き、同期を勝手に始めない。
// 上端の線は、進み具合（光る線）・完了（虹色）・止まった（赤）。
import { useEffect, useRef } from "react";
import { useSwivel } from "./motion";
import type { DeviceKind } from "./api";
import type { CdStatus } from "./CdImport";
import { count } from "./format";
import { Button, Icon, IconButton, StateIcon } from "./ui";
import { kindIcon, kindLabel, t } from "./text";

export type Pop =
  /** 同期の内容（設定が「同期の内容を表示」）。 */
  | { kind: "connect"; key: string; name: string; deviceKind: DeviceKind; addAlbums: number; addSongs: number; freeAfter: string }
  /** 自動で同期している。進み具合は同期の状態から読む。 */
  | { kind: "auto"; key: string; name: string }
  /** 自動の同期が終わった（8 秒で閉じる）。 */
  | { kind: "done"; key: string; name: string; added: number; removed: number }
  /** 空きが足りない（自動で同期の機器でも止める）。 */
  | { kind: "space"; key: string; name: string; short: string }
  /** CD の取り込み画面を離れているあいだの様子。中身は cd から読む。 */
  | { kind: "cd"; key: string }
  /** 画面を離れているあいだに 1 枚取り込み終えた（8 秒で閉じる）。 */
  | { kind: "cd-done"; key: string; title: string | null; tracks: number; review: boolean };

export interface AutoProgress { pct: number; done: number; total: number; title: string | null; canceling: boolean }

const DONE_SECONDS = 8;

export function Pops(props: {
  pops: Pop[];
  progress: (key: string) => AutoProgress | null;
  busy: boolean;
  onSync: (key: string) => void;
  onReview: (key: string) => void;
  onChangeItems: (key: string) => void;
  onCancelSync: () => void;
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

function PopView({ pop, progress, busy, onSync, onReview, onChangeItems, onCancelSync, onDismiss, cd, onOpenCd, onCancelCd, onFinishCd, onReviewCd }: Parameters<typeof Pops>[0] & { pop: Pop }) {
  const dismiss = () => onDismiss(pop.key);
  const ref = useRef<HTMLElement>(null);
  useSwivel(ref);

  // 完了の通知は、しばらくしたら自分で閉じる。
  useEffect(() => {
    if (pop.kind !== "done" && pop.kind !== "cd-done") return;
    const h = window.setTimeout(dismiss, DONE_SECONDS * 1000);
    return () => window.clearTimeout(h);
  }, [pop.kind, pop.key]); // eslint-disable-line react-hooks/exhaustive-deps

  switch (pop.kind) {
    case "connect": {
      const label = kindLabel[pop.deviceKind][0];
      const head = t.connectedPop(pop.name);
      return (
        <section ref={ref} role="dialog" aria-label={head} className="c-pop">
          <div className="hd">
            <span role="img" aria-label={label} title={label}><Icon name={kindIcon[pop.deviceKind]} size={24} /></span>
            <span className="t-head">{head}</span>
          </div>
          <div className="kv tnum">
            <span>{t.popAdd}</span><span>{t.albumsSongs(count(pop.addAlbums), count(pop.addSongs))}</span>
            <span>{t.freeAfter}</span><span>{pop.freeAfter}</span>
          </div>
          <div className="acts">
            <Button kind="primary" disabled={busy} onClick={() => onSync(pop.key)}>{t.sync}</Button>
            <Button onClick={() => onReview(pop.key)}>{t.reviewSync}</Button>
          </div>
          <Close label={t.skipThisTime} onClick={dismiss} />
        </section>
      );
    }
    case "auto": {
      const pr = progress(pop.key);
      const head = t.syncingWith(pop.name);
      return (
        <section ref={ref} role="status" aria-label={head} className="c-pop">
          <div className="edge mto-holo" style={{ width: `${pr?.pct ?? 0}%` }} />
          <div className="hd">
            <Icon name="sync" size={24} />
            <span className="t-head">{head}</span>
          </div>
          <span className="sub t-sub tnum">
            {pr ? `${pr.pct}% · ${t.progressLine(count(pr.done), count(pr.total), pr.title ?? "")}` : " "}
          </span>
          <div className="acts">
            <Button onClick={() => onReview(pop.key)}>{t.details}</Button>
            <Button disabled={pr?.canceling} onClick={onCancelSync}>{pr?.canceling ? t.cancelingSync : t.cancelSync}</Button>
          </div>
          <Close label={t.hideKeepSyncing} onClick={dismiss} />
        </section>
      );
    }
    case "done": {
      const head = t.syncedWith(pop.name);
      const sub = [pop.added > 0 ? t.addedAlbums(count(pop.added)) : null, pop.removed > 0 ? t.removedAlbums(count(pop.removed)) : null].filter(Boolean).join(" · ");
      return (
        <section ref={ref} role="status" aria-label={head} className="c-pop ok">
          <div className="hd">
            <StateIcon state="done" size={24} />
            <span className="t-head">{head}</span>
          </div>
          {sub && <span className="sub t-sub tnum">{sub}</span>}
          <div className="acts">
            <Button kind="text" onClick={() => { onReview(pop.key); dismiss(); }}>{t.seeResults}</Button>
          </div>
          <Close label={t.close} onClick={dismiss} />
        </section>
      );
    }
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
    case "space": {
      const head = t.deviceNeedsSpace(pop.name, pop.short);
      return (
        <section ref={ref} role="alertdialog" aria-label={head} className="c-pop ng">
          <div className="hd">
            <StateIcon state="error" size={24} />
            <span className="t-head tnum">{head}</span>
          </div>
          <span className="sub t-sub">{t.notSynced}</span>
          <div className="acts">
            <Button kind="primary" onClick={() => onReview(pop.key)}>{t.reviewSync}</Button>
            <Button onClick={() => onChangeItems(pop.key)}>{t.changeItems}</Button>
          </div>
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
