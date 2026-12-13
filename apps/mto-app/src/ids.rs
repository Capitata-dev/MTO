//! 記録（設定とプレイリスト）と MTO ID の受け渡し（docs/identity.md）。
//!
//! アプリの中（画面とのやりとり、同期）では、今までどおり曲を相対パスで、アルバムを
//! 「アルバムアーティスト/アルバム」で扱う。ファイルに書くときだけ MTO ID に置き換え、
//! 読むときに今の場所と名前に戻す。場所や名前が変わったときは、読み直しのときに
//! `reconcile` の結果でアプリの中の値を直す。

use mto_core::identity::{IdentityMap, Resolved};
use mto_core::library::{Library, Track};
use mto_core::playlist::PlaylistStore;
use mto_core::rip;
use mto_core::settings::Settings;
use std::collections::HashMap;
use std::path::PathBuf;

pub struct Ids {
    pub path: PathBuf,
    pub map: IdentityMap,
    /// 今の場所 → MTO ID。
    track_of: HashMap<String, String>,
    /// 今の「アルバムアーティスト/アルバム」→ MTO ID。
    album_of: HashMap<String, String>,
}

impl Ids {
    pub fn load() -> Self {
        let path = IdentityMap::default_path();
        let map = IdentityMap::load_from(&path);
        let track_of = map
            .tracks
            .iter()
            .map(|(id, r)| (r.path.clone(), id.clone()))
            .collect();
        let album_of = map
            .albums
            .iter()
            .map(|(id, r)| (r.name.clone(), id.clone()))
            .collect();
        Ids {
            path,
            map,
            track_of,
            album_of,
        }
    }

    /// 読んだライブラリを対応表に結び付けて、対応表を書く。
    pub fn reconcile(&mut self, lib: &Library) -> Resolved {
        let r = self.map.reconcile(lib, disc_id);
        self.track_of = r.id_of_path(lib);
        self.album_of = r.album_ids.clone();
        if let Err(e) = self.map.save_to(&self.path) {
            eprintln!("曲の対応表を書けません: {e}");
        }
        r
    }

    fn track_path(&self, id: &str) -> Option<String> {
        self.map
            .tracks
            .get(self.map.canonical(id))
            .map(|r| r.path.clone())
    }

    fn album_name(&self, id: &str) -> Option<String> {
        self.map
            .albums
            .get(self.map.canonical(id))
            .map(|r| r.name.clone())
    }

    /// 書く前の設定：アルバムを MTO ID にする。
    pub fn settings_to_disk(&self, s: &Settings) -> Settings {
        let mut s = s.clone();
        s.map_albums(|a| self.album_of.get(a).cloned());
        s
    }

    /// 読んだ設定：MTO ID を今の名前にする。
    pub fn settings_from_disk(&self, s: &mut Settings) {
        s.map_albums(|a| self.album_name(a));
    }

    /// 書く前のプレイリスト：曲を MTO ID にする。
    pub fn playlists_to_disk(&self, p: &PlaylistStore) -> PlaylistStore {
        let mut p = p.clone();
        p.map_tracks(|t| self.track_of.get(t).cloned());
        p
    }

    /// 読んだプレイリスト：MTO ID を今の場所にする。
    pub fn playlists_from_disk(&self, p: &mut PlaylistStore) {
        p.map_tracks(|t| self.track_path(t));
    }
}

/// 曲名の分からない CD のアルバムの Disc ID（ファイルから目次を組み直す）。
fn disc_id(tracks: &[&Track]) -> Option<String> {
    let album = tracks.first()?.tags.album.as_deref()?;
    rip::RipMeta::unknown_disc_prefix(album)?;
    let paths: Vec<&std::path::Path> = tracks.iter().map(|t| t.path.as_path()).collect();
    rip::toc_from_rip(album, &paths).map(|t| t.musicbrainz_id())
}
