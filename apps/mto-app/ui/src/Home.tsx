// ホーム（新しい構成）。そのとき来たもの（CD）をカードで一番上に、その下に横に流れる列
//（おすすめ・最近追加・しばらく聴いていない・プレイリスト）、最後にすべてのアルバム。
// デザイン案の「新しい構成」の NewHome の板と同じ。
import { useEffect, useMemo, useState } from "react";
import { api, type AlbumView, type DiscView, type LibraryView, type NewSongs, type PlaylistSummary, type ScanProgress, type SongRow } from "./api";
import { sortAlbums, type Sort } from "./Library";
import { tiltPress } from "./motion";
import { startDrag } from "./drag";
import { count } from "./format";
import { Button, Icon, Select } from "./ui";
import { Strip } from "./Strip";
import type { CdStatus } from "./CdImport";
import { t } from "./text";

const DAY = 86_400_000;
const HALF_YEAR_DAYS = 180;
const ROW_MAX = 24;
const CD_POLL_MS = 4000;

type Covers = Record<string, string | null>;
type Ready = Extract<DiscView, { state: "ready" }>;

export interface HomeProps {
  library: LibraryView;
  /** ライブラリのフォルダーが見つからないとき。アルバムは薄く残し、再生はさせない。 */
  missing: { path: string; error: string } | null;
  /** 読み込み中の進み具合（読み込み中でなければ null）。 */
  scan: ScanProgress | "start" | null;
  onRescan: () => void;
  onChangeFolder: () => void;
  /** 増えた曲（調べ終わったもの）。なければ null。 */
  newSongs: NewSongs | null;
  onReviewNew: () => void;
  onCloseNew: () => void;
  songs: SongRow[] | null;
  playlists: PlaylistSummary[] | null;
  covers: Covers;
  cdDrive: string | null;
  sort: Sort;
  onSort: (s: Sort) => void;
  onOpenAlbum: (key: string) => void;
  onAlbumMenu: (e: React.MouseEvent, key: string) => void;
  onPlayIds: (ids: string[], shuffle: boolean, from: string) => void;
  /** おすすめのまとめを開く（すぐには流さない）。 */
  onOpenMix: (title: string, ids: string[], shuffle: boolean) => void;
  onImportCd: () => void;
  /** CD の取り込み画面を離れているあいだの様子。あればカードに進み具合を出す。 */
  cd: CdStatus | null;
  onCancelCd: () => void;
  onFinishCd: () => void;
  onOpenPlaylist: (p: PlaylistSummary) => void;
  onNewPlaylist: () => void;
  onSeeAll: (title: string, keys: string[]) => void;
  onSeePlaylists: () => void;
}

export function Home(p: HomeProps) {
  const disc = useDisc(p.cdDrive);
  const forgotten = useForgotten(p.library);
  const mixes = useMixes(p.library);
  const now = Date.now();
  const monthAgo = now - 30 * DAY;

  const recentSongs = useMemo(() => (p.songs ?? []).filter((s) => addedMs(s.added) >= monthAgo), [p.songs, monthAgo]);
  const recentAlbums = useMemo(() => sortAlbums(p.library.albums, "added").filter((a) => addedMs(a.added) >= monthAgo), [p.library, monthAgo]);
  const forgottenAlbums = useMemo(() => {
    if (!forgotten) return [];
    const keys = new Set(forgotten.map((s) => s.album_key));
    return p.library.albums.filter((a) => keys.has(a.key));
  }, [forgotten, p.library]);
  const all = useMemo(() => sortAlbums(p.library.albums, p.sort), [p.library, p.sort]);
  const totalSongs = p.library.albums.reduce((n, a) => n + a.tracks, 0);
  // おすすめのアルバム：しばらく聴いていないものと最近のものから、重ならないように少し。
  const picks = useMemo(() => {
    const seen = new Set<string>();
    return [...forgottenAlbums.slice(0, 2), ...recentAlbums.slice(0, 1), ...p.library.albums.slice(-3)]
      .filter((a) => !seen.has(a.key) && !!seen.add(a.key))
      .slice(0, 3);
  }, [forgottenAlbums, recentAlbums, p.library]);

  const albumKeysOf = (songs: SongRow[]) => [...new Set(songs.map((s) => s.album_key))];
  const cv = (key: string) => p.covers[key];

  if (p.scan) {
    const s = p.scan === "start" ? null : p.scan;
    const pct = s && s.total > 0 ? (s.done / s.total) * 100 : 0;
    const known = sortAlbums(p.library.albums, p.sort);
    return (
      <main className="main home">
        <section className="now scan" aria-label={t.tabLibrary}>
          {known.length >= 4 ? (
            <div className="cv mx4">{known.slice(0, 4).map((a) => <i key={a.key} style={p.covers[a.key] ? { backgroundImage: `url(${p.covers[a.key]})` } : undefined} />)}</div>
          ) : (
            <div className="cv ph"><Icon name="library_music" size={48} /></div>
          )}
          <div style={{ minWidth: 0 }}>
            <span className="t-cap">{t.libraryCap(p.library.root)}</span>
            <div className="tt">{t.scanning}</div>
            <span className="t-sub tnum">{s ? t.scanProgress(count(s.done), count(s.total), count(s.albums)) : " "}</span>
            <span className="sbar" role="progressbar" aria-label={t.scanning} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.floor(pct)} style={{ "--p": `${pct.toFixed(1)}%` } as React.CSSProperties} />
          </div>
        </section>
        {known.length > 0 && (
          <section className="row">
            <div className="rh">
              <h2 className="rt">{t.allAlbums}</h2>
              <span className="t-sub tnum">{t.albumsScanning(count(known.length))}</span>
            </div>
            <div className="grid">
              {known.map((a) => <AlbumCard key={a.key} a={a} cover={p.covers[a.key]} onOpen={p.onOpenAlbum} onMenu={p.onAlbumMenu} />)}
            </div>
          </section>
        )}
      </main>
    );
  }

  if (p.missing) {
    return (
      <main className="main home">
        <section className="now miss" aria-label={t.tabLibrary}>
          <div className="cv ph"><Icon name="folder_off" size={48} /></div>
          <div style={{ minWidth: 0 }}>
            <span className="t-cap">{t.libraryCap(p.missing.path)}</span>
            <div className="tt" title={p.missing.error}>{t.folderNotFound}</div>
            <span className="t-sub">{t.folderMissingSub}</span>
          </div>
          <div className="acts">
            <button type="button" className="c-btn primary large" onClick={p.onRescan}>{t.rescan}</button>
            <button type="button" className="c-btn text" onClick={p.onChangeFolder}>{t.changeFolder}</button>
          </div>
        </section>
        {p.library.albums.length > 0 && (
          <section className="row gone" aria-hidden="true">
            <div className="rh">
              <h2 className="rt">{t.allAlbums}</h2>
              <span className="t-sub tnum">{t.albumsN2(count(p.library.albums.length))}</span>
            </div>
            <div className="grid">
              {sortAlbums(p.library.albums, p.sort).map((a) => <AlbumCard key={a.key} a={a} cover={p.covers[a.key]} onOpen={() => undefined} onMenu={() => undefined} />)}
            </div>
          </section>
        )}
      </main>
    );
  }

  return (
    <main className="main home">
      {p.cd ? (
        <CdWorkCard s={p.cd} drive={p.cdDrive ?? ""} onOpen={p.onImportCd} onCancel={p.onCancelCd} onFinish={p.onFinishCd} />
      ) : (
        disc && <CdCard disc={disc} cover={null} onImport={p.onImportCd} />
      )}
      {!disc && !p.cd && p.newSongs && <NewSongsCard v={p.newSongs} covers={p.covers} onReview={p.onReviewNew} onClose={p.onCloseNew} />}

      <section className="row">
        <div className="rh"><h2 className="rt">{t.forYou}</h2></div>
        <Strip className="strip">
          {p.songs && p.songs.length > 0 && (
            <MixCard
              card={`mix:${t.shuffleAll}`}
              title={t.shuffleAll}
              sub={t.songsN(count(p.songs.length))}
              covers={albumKeysOf(p.songs).slice(0, 4).map(cv)}
              onClick={() => p.onOpenMix(t.shuffleAll, p.songs!.map((s) => s.id), true)}
            />
          )}
          {mixes.played.length > 0 && (
            <MixCard
              card={`mix:${t.playedSongs}`}
              title={t.playedSongs}
              sub={t.songsN(count(mixes.played.length))}
              covers={albumKeysOf(mixes.played).slice(0, 4).map(cv)}
              onClick={() => p.onOpenMix(t.playedSongs, mixes.played.map((s) => s.id), false)}
            />
          )}
          {mixes.most.length > 0 && (
            <MixCard
              card={`mix:${t.mostPlayedSongs}`}
              title={t.mostPlayedSongs}
              sub={t.songsN(count(mixes.most.length))}
              covers={albumKeysOf(mixes.most).slice(0, 4).map(cv)}
              onClick={() => p.onOpenMix(t.mostPlayedSongs, mixes.most.map((s) => s.id), false)}
            />
          )}
          {mixes.artists.map((m) => (
            <MixCard
              key={m.name}
              card={`mix:${t.artistMix(m.name)}`}
              title={t.artistMix(m.name)}
              sub={t.songsN(count(m.songs.length))}
              covers={albumKeysOf(m.songs).slice(0, 4).map(cv)}
              onClick={() => p.onOpenMix(t.artistMix(m.name), m.songs.map((s) => s.id), false)}
            />
          ))}
          {recentSongs.length > 0 && (
            <MixCard
              card={`mix:${t.recentSongs}`}
              title={t.recentSongs}
              sub={t.thisMonthSongs(count(recentSongs.length))}
              covers={albumKeysOf(recentSongs).slice(0, 4).map(cv)}
              onClick={() => p.onOpenMix(t.recentSongs, recentSongs.map((s) => s.id), false)}
            />
          )}
          {forgotten && forgotten.length > 0 && (
            <MixCard
              card={`mix:${t.forgottenSongs}`}
              title={t.forgottenSongs}
              sub={t.forgottenSongsSub(count(forgotten.length))}
              covers={albumKeysOf(forgotten).slice(0, 4).map(cv)}
              onClick={() => p.onOpenMix(t.forgottenSongs, forgotten.map((s) => s.id), true)}
            />
          )}
          {picks.map((a) => <AlbumCard key={a.key} a={a} cover={cv(a.key)} onOpen={p.onOpenAlbum} onMenu={p.onAlbumMenu} />)}
        </Strip>
      </section>

      {recentAlbums.length > 0 && (
        <AlbumRow
          title={t.recentAlbums}
          sub={t.thisMonthAlbums(count(recentAlbums.length))}
          albums={recentAlbums}
          covers={p.covers}
          onOpen={p.onOpenAlbum}
          onMenu={p.onAlbumMenu}
          onSeeAll={() => p.onSeeAll(t.recentAlbums, recentAlbums.map((a) => a.key))}
        />
      )}

      {forgottenAlbums.length > 0 && (
        <AlbumRow
          title={t.forgottenAlbums}
          sub={t.overHalfYear}
          albums={forgottenAlbums}
          covers={p.covers}
          onOpen={p.onOpenAlbum}
          onMenu={p.onAlbumMenu}
          onSeeAll={() => p.onSeeAll(t.forgottenAlbums, forgottenAlbums.map((a) => a.key))}
        />
      )}

      <section className="row">
        <div className="rh">
          <h2 className="rt">{t.playlists}</h2>
          {/* まだ 1 つもないときは「0つ」も「すべて見る」も出さない（機器の欄のアルバムと同じ）。 */}
          {!!p.playlists?.length && <span className="t-sub tnum">{t.playlistsN(count(p.playlists.length))}</span>}
          {!!p.playlists?.length && <button type="button" className="c-btn text" onClick={p.onSeePlaylists}>{t.seeAll}</button>}
        </div>
        <Strip className="strip">
          <button type="button" className="alb" onClick={p.onNewPlaylist}>
            <span className="newpl"><span><Icon name="add" size={32} />{t.newPlaylistCard}</span></span>
          </button>
          {(p.playlists ?? []).slice(0, ROW_MAX).map((pl) => (
            <MixCard key={pl.id} card={`playlist:${pl.id}`} title={pl.name} sub={t.songsN(count(pl.tracks))} covers={pl.album_keys.slice(0, 4).map(cv)} onClick={() => p.onOpenPlaylist(pl)} />
          ))}
        </Strip>
      </section>

      <section className="row">
        <div className="rh">
          <h2 className="rt">{t.allAlbums}</h2>
          <span className="t-sub tnum">{t.allAlbumsSub(count(all.length), count(totalSongs))}</span>
          <span className="end">
            <Select<Sort>
              width="w1"
              value={p.sort}
              label={t.allAlbums}
              options={[["artist", t.sortArtist], ["added", t.sortAdded], ["year", t.sortYear], ["album", t.sortAlbum]]}
              onChange={p.onSort}
            />
          </span>
        </div>
        <div className="grid">
          {all.map((a) => <AlbumCard key={a.key} a={a} cover={cv(a.key)} onOpen={p.onOpenAlbum} onMenu={p.onAlbumMenu} />)}
        </div>
      </section>
    </main>
  );
}

/** ライブラリの日付は秒で届く。ミリ秒にそろえる。 */
function addedMs(added: number | null): number {
  if (!added) return 0;
  return added < 1e12 ? added * 1000 : added;
}

/** 半年以上聴いていない曲（自動更新プレイリストの「久しぶりの曲」と同じ決まり）。 */
function useForgotten(library: LibraryView): SongRow[] | null {
  const [songs, setSongs] = useState<SongRow[] | null>(null);
  useEffect(() => {
    let alive = true;
    api
      .playlistPreview({ kind: "forgotten", days: HALF_YEAR_DAYS }, 100_000)
      .then((v) => alive && setSongs(v.songs), () => alive && setSongs([]));
    return () => {
      alive = false;
    };
  }, [library]);
  return songs;
}

/** 聴いた記録から作るおすすめ：最近再生した曲・よく聴く曲・よく聴くアーティストのミックス（2 人まで）。
 *  ホームを開くたびに作り直す一時的なもの（プレイリストとしては残さない）。 */
function useMixes(library: LibraryView): { played: SongRow[]; most: SongRow[]; artists: { name: string; songs: SongRow[] }[] } {
  const [v, setV] = useState<{ played: SongRow[]; most: SongRow[]; artists: { name: string; songs: SongRow[] }[] }>({ played: [], most: [], artists: [] });
  useEffect(() => {
    let alive = true;
    void (async () => {
      try {
        const [played, most] = await Promise.all([api.playlistPreview({ kind: "played" }, 100), api.playlistPreview({ kind: "most-played" }, 100)]);
        // よく聴く曲のアーティストを、曲の数の多い順に 2 人。
        const n = new Map<string, number>();
        for (const s of most.songs) {
          const a = s.artist.split(/[;,、]/)[0].trim();
          if (a) n.set(a, (n.get(a) ?? 0) + 1);
        }
        const top = [...n.entries()].sort((x, y) => y[1] - x[1]).slice(0, 2).map(([a]) => a);
        const artists = (await Promise.all(top.map(async (name) => ({ name, songs: (await api.playlistPreview({ kind: "artist", name }, 50)).songs }))))
          .filter((m) => m.songs.length >= 5);
        if (alive) setV({ played: played.songs, most: most.songs, artists });
      } catch {
        if (alive) setV({ played: [], most: [], artists: [] });
      }
    })();
    return () => {
      alive = false;
    };
  }, [library]);
  return v;
}

/** ドライブに入っている CD。音楽の CD のときだけ返す。 */
function useDisc(drive: string | null): Ready | null {
  const [disc, setDisc] = useState<Ready | null>(null);
  useEffect(() => {
    if (!drive) return;
    let alive = true;
    const look = () =>
      api.cdInfo(drive).then(
        (d) => alive && setDisc(d.state === "ready" ? d : null),
        () => alive && setDisc(null),
      );
    void look();
    const h = window.setInterval(() => void look(), CD_POLL_MS);
    return () => {
      alive = false;
      window.clearInterval(h);
    };
  }, [drive]);
  return disc;
}

function CdCard({ disc, onImport }: { disc: Ready; cover: string | null; onImport: () => void }) {
  const rel = disc.releases[0];
  const [cover, setCover] = useState<string | null>(null);
  useEffect(() => {
    if (!rel) return;
    let alive = true;
    api.cdCover(rel.release_id).then((u) => alive && setCover(u), () => undefined);
    return () => {
      alive = false;
    };
  }, [rel?.release_id]); // eslint-disable-line react-hooks/exhaustive-deps
  const meta = [rel?.artist, rel?.date?.slice(0, 4), t.cdSongs(disc.tracks.length), t.cdMinutes(Math.round(disc.total_seconds / 60))].filter(Boolean) as string[];
  return (
    <section className="now" aria-label="CD">
      <div className="cv" style={cover ? { backgroundImage: `url(${cover})` } : undefined}>{!cover && <Icon name="album" size={48} />}</div>
      <div style={{ minWidth: 0 }}>
        <span className="t-cap">{t.cdCap(disc.drive)}</span>
        <div className="tt">{rel?.title ?? "Audio CD"}</div>
        <span className="t-sub">{t.cdMeta(meta)}</span>
      </div>
      <div className="acts">
        <button type="button" className="c-btn primary large" onClick={onImport}>{t.cdOpen}</button>
        <button type="button" className="c-btn text" onClick={() => void api.cdToggleTray(disc.drive)}>{t.cdEject}</button>
      </div>
    </section>
  );
}

/** 取り込みの画面を離れているあいだの CD のカード。取り込み中は進み具合、連続取り込みなら次の盤を待つ。 */
function CdWorkCard({ s, drive, onOpen, onCancel, onFinish }: { s: CdStatus; drive: string; onOpen: () => void; onCancel: () => void; onFinish: () => void }) {
  const release = s.kind === "running" ? s.release : null;
  const [cover, setCover] = useState<string | null>(null);
  useEffect(() => {
    setCover(null);
    if (!release) return;
    let alive = true;
    api.cdCover(release).then((u) => alive && setCover(u), () => undefined);
    return () => {
      alive = false;
    };
  }, [release]);
  const head = s.kind === "running" ? s.title ?? t.unknownAlbum : s.kind === "waiting" ? t.insertNextCd : t.cantReadTrack(String(s.track));
  return (
    <section className="now" aria-label="CD">
      <div className="cv" style={cover ? { backgroundImage: `url(${cover})` } : undefined}>{!cover && <Icon name={s.kind === "paused" ? "error" : "album"} size={48} />}</div>
      <div style={{ minWidth: 0 }}>
        <span className="t-cap">{t.cdCap(drive)}</span>
        <div className={s.kind === "paused" ? "tt err" : "tt"}>{head}</div>
        {s.kind === "running" && (
          <>
            <span className="t-sub tnum">
              {[t.cdProgress(count(s.done), count(s.total)), s.minLeft !== null ? t.minsLeft(String(s.minLeft)) : null].filter(Boolean).join(" · ")}
            </span>
            <div className="pgbar" role="progressbar" aria-label={t.cdTitle} aria-valuemin={0} aria-valuemax={100} aria-valuenow={s.pct} style={{ "--p": `${s.pct}%` } as React.CSSProperties} />
          </>
        )}
      </div>
      <div className="acts">
        <button type="button" className="c-btn primary large" onClick={onOpen}>{t.cdOpen}</button>
        {s.kind === "running" && <Button kind="text" disabled={s.canceling} onClick={onCancel}>{s.canceling ? t.cancelingSync : t.abort}</Button>}
        {s.kind === "waiting" && <Button kind="text" onClick={onFinish}>{t.finishBatch}</Button>}
      </div>
    </section>
  );
}

function NewSongsCard({ v, covers, onReview, onClose }: { v: NewSongs; covers: Covers; onReview: () => void; onClose: () => void }) {
  const added = v.albums.filter((a) => a.status === "added").length;
  const review = v.albums.filter((a) => a.status === "review").length;
  const keys = v.albums.map((a) => a.album_key).slice(0, 4);
  return (
    <section className="now" aria-label={t.folderAddedCap(v.root)}>
      {keys.length >= 4 ? (
        <div className="cv mx4">{keys.map((k) => <i key={k} style={covers[k] ? { backgroundImage: `url(${covers[k]})` } : undefined} />)}</div>
      ) : (
        <div className="cv" style={covers[keys[0]] ? { backgroundImage: `url(${covers[keys[0]]})` } : undefined}>{!covers[keys[0]] && <Icon name="library_add" size={48} />}</div>
      )}
      <div style={{ minWidth: 0 }}>
        <span className="t-cap">{t.folderAddedCap(v.root)}</span>
        <div className="tt tnum">{t.albumsSongs(count(v.albums.length), count(v.songs))}</div>
        <span className="t-sub tnum">
          {added > 0 && t.infoAdded(count(added))}
          {added > 0 && review > 0 && " · "}
          {review > 0 && <><span className="mk" />{t.toReview(count(review))}</>}
        </span>
      </div>
      <div className="acts">
        {review > 0 && <button type="button" className="c-btn primary large" onClick={onReview}>{t.review}</button>}
        <button type="button" className={review > 0 ? "c-btn text" : "c-btn primary large"} onClick={onClose}>{t.close}</button>
      </div>
    </section>
  );
}

function AlbumRow(p: { title: string; sub: string; albums: AlbumView[]; covers: Covers; onOpen: (k: string) => void; onMenu: (e: React.MouseEvent, k: string) => void; onSeeAll: () => void }) {
  return (
    <section className="row">
      <div className="rh">
        <h2 className="rt">{p.title}</h2>
        <span className="t-sub tnum">{p.sub}</span>
        <button type="button" className="c-btn text" onClick={p.onSeeAll}>{t.seeAll}</button>
      </div>
      <Strip className="strip">
        {p.albums.slice(0, ROW_MAX).map((a) => <AlbumCard key={a.key} a={a} cover={p.covers[a.key]} onOpen={p.onOpen} onMenu={p.onMenu} />)}
      </Strip>
    </section>
  );
}

export function AlbumCard({ a, cover, onOpen, onMenu, sub }: { a: AlbumView; cover: string | null | undefined; onOpen: (k: string) => void; onMenu: (e: React.MouseEvent, k: string) => void; sub?: string }) {
  return (
    // ジャケット・名前・補足をまとめて 1 つの範囲にする（「操作の決まり」の板）。
    <button
      type="button"
      className="alb"
      data-album={a.key}
      aria-label={a.title}
      onPointerDown={(e) => {
        const cv = e.currentTarget.querySelector<HTMLElement>(".cv");
        if (cv) tiltPress(cv, e);
        startDrag(e, { kind: "album", key: a.key, label: a.title, cover });
      }}
      onClick={() => onOpen(a.key)}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(e, a.key);
      }}
    >
      <span className="cv" style={cover ? { backgroundImage: `url(${cover})` } : undefined}>
        {!cover && <span className="cv-t">{a.title}</span>}
      </span>
      <span className="a1" title={a.title}>{a.title}</span>
      <span className="a2 tnum">{sub ?? (a.artist || t.unknownArtist)}</span>
    </button>
  );
}

/** まとめ・プレイリストのカード。card は開く画面の印（ジャケットが開いた画面との間を動くのに使う）。 */
function MixCard({ card, title, sub, covers, onClick }: { card: string; title: string; sub: string; covers: (string | null | undefined)[]; onClick: () => void }) {
  const four = [0, 1, 2, 3].map((i) => covers[i]);
  return (
    <button type="button" className="alb" data-card={card} onClick={onClick} onPointerDown={(e) => tiltPress(e.currentTarget, e)}>
      <span className="mx4">
        {four.map((u, i) => <i key={i} style={u ? { backgroundImage: `url(${u})` } : undefined} />)}
      </span>
      <span className="a1" title={title}>{title}</span>
      <span className="a2">{sub}</span>
    </button>
  );
}
