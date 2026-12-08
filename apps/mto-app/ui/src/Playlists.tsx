// プレイリストの一覧。上に自動プレイリスト（AUTOMATIC）、下に自分で作ったプレイリスト（MY PLAYLISTS）。
// ジャケットは入っている曲のアルバムを 4 枚まで 2×2 に並べる。選んだ設定（雰囲気など）はくり返さない。
import type { AutoRule, PlaylistSummary } from "./api";
import { count, lengthText } from "./format";
import { Button, Icon, type IconName } from "./ui";
import { t } from "./text";

export const ruleIcon: Record<AutoRule["kind"], IconName> = {
  mood: "palette",
  random: "shuffle",
  recent: "schedule",
  forgotten: "history",
  "sync-added": "sync",
};

function Mix({ p, covers, onOpen, onMenu }: { p: PlaylistSummary; covers: Record<string, string | null>; onOpen: () => void; onMenu: (e: React.MouseEvent) => void }) {
  const cells = [0, 1, 2, 3].map((i) => {
    const key = p.album_keys[i];
    const url = key ? covers[key] : null;
    return <i key={i} style={url ? { backgroundImage: `url(${url})` } : undefined} />;
  });
  return (
    <button
      type="button"
      className="mix"
      onClick={onOpen}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(e);
      }}
    >
      <span className="mix-cover" aria-hidden="true">{cells}</span>
      <span style={{ display: "flex", flexDirection: "column", gap: 2, minWidth: 0 }}>
        <span className="nm">
          {p.rule && (
            <span role="img" aria-label={t.ruleLabel[p.rule.kind]} title={t.ruleLabel[p.rule.kind]}>
              <Icon name={ruleIcon[p.rule.kind]} />
            </span>
          )}
          <span title={p.name}>{p.name}</span>
        </span>
        <span className="sb tnum">{t.songsLength(count(p.tracks), lengthText(p.duration_ms))}</span>
      </span>
    </button>
  );
}

export function Playlists(props: {
  lists: PlaylistSummary[] | null;
  error: string | null;
  covers: Record<string, string | null>;
  onNewAuto: () => void;
  /** 自分で作るプレイリストの作り方はデザインがまだないので、渡さなければ押せない。 */
  onNew?: () => void;
  onOpen: (p: PlaylistSummary) => void;
  onMenu: (e: React.MouseEvent, p: PlaylistSummary) => void;
}) {
  const lists = props.lists ?? [];
  const auto = lists.filter((p) => p.rule);
  const mine = lists.filter((p) => !p.rule);
  const section = (cap: string, items: PlaylistSummary[]) =>
    items.length > 0 && (
      <section className="pl-sec">
        <h2 className="t-cap" style={{ margin: 0 }}>{cap}</h2>
        <div className="pl-grid">
          {items.map((p) => (
            <Mix key={p.id} p={p} covers={props.covers} onOpen={() => props.onOpen(p)} onMenu={(e) => props.onMenu(e, p)} />
          ))}
        </div>
      </section>
    );
  return (
    <main className="main" style={{ gap: 28 }}>
      <div className="h8" style={{ justifyContent: "space-between", gap: 16, flexWrap: "wrap" }}>
        <div className="h8" style={{ alignItems: "baseline", gap: 12 }}>
          <h1 className="t-title">{t.playlists}</h1>
          {props.lists && <span className="t-sub tnum">{t.playlistsCount(count(lists.length))}</span>}
        </div>
        <div className="h8">
          <Button icon="autorenew" iconSize={16} onClick={props.onNewAuto}>{t.newAutoPlaylist}</Button>
          <Button icon="add" iconSize={16} disabled={!props.onNew} onClick={props.onNew}>{t.newPlaylist}</Button>
        </div>
      </div>
      {props.error && <span className="t-sub">{props.error}</span>}
      {section(t.automatic, auto)}
      {section(t.myPlaylists, mine)}
    </main>
  );
}
