// MTO Link を入れる（LinkPc の板の「MTO Link を入れる」）。QR コードはリリースのページ。
import { Button, Dialog } from "./ui";
import { t } from "./text";
import type { PairView } from "./api";

export const LINK_URL = "github.com/Capitata-dev/MTO/releases";

/** https://{LINK_URL} の QR コード（誤り訂正 M、33×33）。segno で作った形をそのまま描く。 */
const QR_SIZE = 33;
const QR_PATH =
  "M0 0h7v1h-7zM9 0h2v1h-2zM16 0h1v1h-1zM19 0h3v1h-3zM23 0h1v1h-1zM26 0h7v1h-7zM0 1h1v1h-1zM6 1h1v1h-1zM8 1h2v1h-2zM12 1h1v1h-1zM14 1h1v1h-1zM17 1h1v1h-1zM21 1h1v1h-1zM23 1h2v1h-2zM26 1h1v1h-1zM32 1h1v1h-1zM0 2h1v1h-1zM2 2h3v1h-3zM6 2h1v1h-1zM8 2h1v1h-1zM11 2h2v1h-2zM14 2h1v1h-1zM16 2h1v1h-1zM19 2h1v1h-1zM22 2h1v1h-1zM24 2h1v1h-1zM26 2h1v1h-1zM28 2h3v1h-3zM32 2h1v1h-1zM0 3h1v1h-1zM2 3h3v1h-3zM6 3h1v1h-1zM12 3h1v1h-1zM15 3h2v1h-2zM18 3h1v1h-1zM22 3h1v1h-1zM26 3h1v1h-1zM28 3h3v1h-3zM32 3h1v1h-1zM0 4h1v1h-1zM2 4h3v1h-3zM6 4h1v1h-1zM10 4h1v1h-1zM13 4h2v1h-2zM17 4h1v1h-1zM20 4h1v1h-1zM24 4h1v1h-1zM26 4h1v1h-1zM28 4h3v1h-3zM32 4h1v1h-1zM0 5h1v1h-1zM6 5h1v1h-1zM9 5h1v1h-1zM12 5h1v1h-1zM15 5h1v1h-1zM19 5h4v1h-4zM24 5h1v1h-1zM26 5h1v1h-1zM32 5h1v1h-1zM0 6h7v1h-7zM8 6h1v1h-1zM10 6h1v1h-1zM12 6h1v1h-1zM14 6h1v1h-1zM16 6h1v1h-1zM18 6h1v1h-1zM20 6h1v1h-1zM22 6h1v1h-1zM24 6h1v1h-1zM26 6h7v1h-7zM11 7h3v1h-3zM17 7h1v1h-1zM19 7h2v1h-2zM24 7h1v1h-1zM1 8h3v1h-3zM5 8h2v1h-2zM10 8h2v1h-2zM15 8h1v1h-1zM17 8h3v1h-3zM21 8h4v1h-4zM30 8h2v1h-2zM2 9h4v1h-4zM7 9h3v1h-3zM11 9h1v1h-1zM15 9h7v1h-7zM23 9h1v1h-1zM26 9h2v1h-2zM29 9h4v1h-4zM0 10h2v1h-2zM6 10h2v1h-2zM10 10h1v1h-1zM12 10h1v1h-1zM14 10h3v1h-3zM18 10h1v1h-1zM22 10h2v1h-2zM25 10h5v1h-5zM31 10h2v1h-2zM0 11h1v1h-1zM3 11h2v1h-2zM9 11h1v1h-1zM16 11h2v1h-2zM25 11h3v1h-3zM29 11h1v1h-1zM0 12h7v1h-7zM8 12h6v1h-6zM15 12h2v1h-2zM20 12h1v1h-1zM22 12h3v1h-3zM28 12h2v1h-2zM1 13h3v1h-3zM8 13h4v1h-4zM14 13h3v1h-3zM19 13h1v1h-1zM21 13h1v1h-1zM27 13h1v1h-1zM31 13h1v1h-1zM0 14h1v1h-1zM3 14h2v1h-2zM6 14h3v1h-3zM14 14h3v1h-3zM18 14h4v1h-4zM24 14h1v1h-1zM26 14h3v1h-3zM1 15h1v1h-1zM7 15h1v1h-1zM9 15h1v1h-1zM14 15h1v1h-1zM16 15h1v1h-1zM18 15h1v1h-1zM20 15h2v1h-2zM23 15h1v1h-1zM25 15h2v1h-2zM29 15h2v1h-2zM0 16h1v1h-1zM2 16h2v1h-2zM5 16h3v1h-3zM10 16h4v1h-4zM15 16h1v1h-1zM17 16h2v1h-2zM20 16h3v1h-3zM25 16h2v1h-2zM28 16h3v1h-3zM1 17h1v1h-1zM10 17h2v1h-2zM13 17h1v1h-1zM15 17h1v1h-1zM17 17h1v1h-1zM19 17h8v1h-8zM28 17h2v1h-2zM31 17h2v1h-2zM1 18h4v1h-4zM6 18h1v1h-1zM9 18h1v1h-1zM11 18h4v1h-4zM16 18h3v1h-3zM20 18h3v1h-3zM24 18h5v1h-5zM30 18h2v1h-2zM2 19h3v1h-3zM11 19h4v1h-4zM18 19h2v1h-2zM23 19h3v1h-3zM28 19h1v1h-1zM32 19h1v1h-1zM0 20h1v1h-1zM3 20h2v1h-2zM6 20h1v1h-1zM12 20h1v1h-1zM14 20h2v1h-2zM17 20h1v1h-1zM21 20h1v1h-1zM29 20h2v1h-2zM0 21h1v1h-1zM2 21h1v1h-1zM4 21h1v1h-1zM7 21h4v1h-4zM13 21h1v1h-1zM16 21h1v1h-1zM18 21h4v1h-4zM30 21h1v1h-1zM32 21h1v1h-1zM2 22h1v1h-1zM5 22h2v1h-2zM8 22h1v1h-1zM10 22h1v1h-1zM13 22h1v1h-1zM15 22h4v1h-4zM21 22h1v1h-1zM23 22h1v1h-1zM25 22h2v1h-2zM31 22h2v1h-2zM1 23h1v1h-1zM3 23h1v1h-1zM7 23h1v1h-1zM9 23h2v1h-2zM12 23h1v1h-1zM14 23h1v1h-1zM16 23h1v1h-1zM18 23h1v1h-1zM24 23h1v1h-1zM26 23h3v1h-3zM31 23h1v1h-1zM0 24h1v1h-1zM3 24h4v1h-4zM9 24h2v1h-2zM12 24h1v1h-1zM14 24h2v1h-2zM18 24h1v1h-1zM22 24h1v1h-1zM24 24h5v1h-5zM31 24h2v1h-2zM8 25h1v1h-1zM11 25h1v1h-1zM14 25h7v1h-7zM24 25h1v1h-1zM28 25h2v1h-2zM31 25h1v1h-1zM0 26h7v1h-7zM11 26h1v1h-1zM13 26h1v1h-1zM16 26h1v1h-1zM18 26h3v1h-3zM23 26h2v1h-2zM26 26h1v1h-1zM28 26h1v1h-1zM0 27h1v1h-1zM6 27h1v1h-1zM8 27h1v1h-1zM10 27h1v1h-1zM12 27h1v1h-1zM16 27h1v1h-1zM18 27h1v1h-1zM20 27h5v1h-5zM28 27h4v1h-4zM0 28h1v1h-1zM2 28h3v1h-3zM6 28h1v1h-1zM11 28h3v1h-3zM17 28h3v1h-3zM21 28h8v1h-8zM30 28h1v1h-1zM0 29h1v1h-1zM2 29h3v1h-3zM6 29h1v1h-1zM8 29h2v1h-2zM11 29h1v1h-1zM14 29h2v1h-2zM18 29h1v1h-1zM20 29h4v1h-4zM27 29h1v1h-1zM29 29h4v1h-4zM0 30h1v1h-1zM2 30h3v1h-3zM6 30h1v1h-1zM8 30h1v1h-1zM12 30h1v1h-1zM14 30h1v1h-1zM16 30h1v1h-1zM18 30h1v1h-1zM20 30h1v1h-1zM22 30h1v1h-1zM26 30h2v1h-2zM29 30h2v1h-2zM0 31h1v1h-1zM6 31h1v1h-1zM8 31h1v1h-1zM11 31h2v1h-2zM17 31h2v1h-2zM20 31h1v1h-1zM22 31h1v1h-1zM25 31h1v1h-1zM27 31h2v1h-2zM32 31h1v1h-1zM0 32h7v1h-7zM9 32h3v1h-3zM14 32h2v1h-2zM17 32h1v1h-1zM19 32h1v1h-1zM21 32h1v1h-1zM23 32h1v1h-1zM28 32h1v1h-1zM30 32h1v1h-1z";

/** 初めてつないだ MTO Link とペアにする（LinkPair の板）。6 桁を 3 桁ずつ空けて大きく出す。 */
export function PairDialog({ pair, onCancel }: { pair: PairView; onCancel: () => void }) {
  return (
    <Dialog title={t.pairTitle(pair.name || t.phone)} width={460} onClose={onCancel} foot={<Button large onClick={onCancel}>{t.cancel}</Button>}>
      <div className="pair">
        <span className="n-hero">{`${pair.code.slice(0, 3)} ${pair.code.slice(3)}`}</span>
        <span className="t-sub">{t.pairHint}</span>
      </div>
    </Dialog>
  );
}

export function LinkDialog({ onClose }: { onClose: () => void }) {
  return (
    <Dialog title={t.linkTitle} width={520} onClose={onClose} foot={<Button large onClick={onClose}>{t.close}</Button>}>
      <div className="lk">
        <svg viewBox={`-2 -2 ${QR_SIZE + 4} ${QR_SIZE + 4}`} width={168} height={168} role="img" aria-label={`https://${LINK_URL}`}>
          <rect x={-2} y={-2} width={QR_SIZE + 4} height={QR_SIZE + 4} fill="#F2F3F5" />
          <path d={QR_PATH} fill="#0B0B0D" shapeRendering="crispEdges" />
        </svg>
        <ol>
          {t.linkSteps.map((s) => (
            <li key={s}>{s}</li>
          ))}
        </ol>
      </div>
      <span className="t-sub">{t.linkNote(LINK_URL)}</span>
    </Dialog>
  );
}
