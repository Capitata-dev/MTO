// アーティスト名を 1 人ずつ押せるように並べる。「A feat. B, C」なら A・B・C がそれぞれアーティストの画面へのリンク。
// 区切りの言葉（feat. や ,）はそのまま文字で出す。
import { artistParts } from "./format";

export function ArtistLinks(p: { name: string | null | undefined; className?: string; onOpen?: (name: string) => void }) {
  const parts = artistParts(p.name ?? "");
  return (
    <span className={p.className} title={p.name ?? undefined}>
      {parts.map((x, i) =>
        i % 2 === 1 ? (
          <span key={i} className="sep">{x}</span>
        ) : p.onOpen ? (
          <button
            key={i}
            type="button"
            className="lnk"
            onClick={(e) => {
              e.stopPropagation();
              p.onOpen!(x);
            }}
            onDoubleClick={(e) => e.stopPropagation()}
          >
            {x}
          </button>
        ) : (
          <span key={i}>{x}</span>
        ),
      )}
    </span>
  );
}
