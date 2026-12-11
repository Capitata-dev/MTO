//! 機器の中での曲の並べ方（docs/device-layout.md）。
//!
//! 標準の形: `アルバムアーティスト/アルバム/01 曲名.flac`。
//! 複数枚組はフォルダを分けず `1-01 曲名.flac` にする。

/// 並べ方に使うタグ。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutTags {
    pub album_artist: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub title: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub compilation: bool,
}

/// 機器の中でのフォルダーの分け方。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FolderLayout {
    /// `アーティスト/アルバム/01 曲名.flac`（標準）。
    #[default]
    ArtistAlbum,
    /// `アルバム/01 曲名.flac`。
    Album,
    /// フォルダーを分けず `アーティスト - 曲名.flac`。
    Flat,
    /// ライブラリの中と同じフォルダー構成（拡張子だけ機器に置く形式に合わせる）。
    SameAsLibrary,
}

/// 並べ方の設定。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutOptions {
    /// 複数枚組を `Disc 1/` のようにフォルダで分けるか。標準は分けない。
    pub split_discs: bool,
    /// フォルダーの分け方。`SameAsLibrary` は `library::device_paths_with` が扱い、
    /// ここでは `ArtistAlbum` と同じに扱う。
    pub folders: FolderLayout,
}

pub const UNKNOWN_ARTIST: &str = "Unknown Artist";
pub const UNKNOWN_ALBUM: &str = "Unknown Album";
pub const VARIOUS_ARTISTS: &str = "Various Artists";

/// 1つの名前（フォルダ名・ファイル名）の長さの上限（文字数）。
/// exFAT / FAT の上限は 255 だが、深い階層でも収まるよう短めにする。
pub const MAX_COMPONENT_CHARS: usize = 120;

/// 機器の音楽フォルダからの相対パスを、フォルダ名・ファイル名の並びで返す。
///
/// - `source_stem`: 元のファイル名（拡張子なし）。曲名がないときに使う。
/// - `ext`: 機器に置く形式の拡張子（`flac` など）。
/// - `multi_disc`: このアルバムが複数枚組か。アルバム全体を見て呼び出し側が決める。
pub fn device_path(
    tags: &LayoutTags,
    source_stem: &str,
    ext: &str,
    multi_disc: bool,
    opts: &LayoutOptions,
) -> Vec<String> {
    let artist_dir = artist_folder(tags);
    let album_dir = non_empty(&tags.album).unwrap_or(UNKNOWN_ALBUM).to_string();

    let title = non_empty(&tags.title).unwrap_or(source_stem);
    let disc = tags.disc.filter(|&d| d > 0).unwrap_or(1);
    let prefix = match (
        tags.track.filter(|&t| t > 0),
        multi_disc && !opts.split_discs,
    ) {
        (Some(t), true) => format!("{disc}-{t:02} "),
        (Some(t), false) => format!("{t:02} "),
        (None, _) => String::new(),
    };
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    if opts.folders == FolderLayout::Flat {
        let artist = non_empty(&tags.artist)
            .map(str::to_string)
            .unwrap_or_else(|| artist_dir.clone());
        return vec![sanitize_file_name(&format!("{artist} - {title}"), &ext)];
    }
    let file_name = sanitize_file_name(&format!("{prefix}{title}"), &ext);

    let mut parts = Vec::new();
    if opts.folders != FolderLayout::Album {
        parts.push(sanitize_component(&artist_dir));
    }
    parts.push(sanitize_component(&album_dir));
    if multi_disc && opts.split_discs {
        parts.push(format!("Disc {disc}"));
    }
    parts.push(file_name);
    parts
}

/// アーティストのフォルダ名。アルバムアーティスト → コンピレーションなら Various Artists → アーティスト。
fn artist_folder(tags: &LayoutTags) -> String {
    if let Some(a) = non_empty(&tags.album_artist) {
        return a.to_string();
    }
    if tags.compilation {
        return VARIOUS_ARTISTS.to_string();
    }
    non_empty(&tags.artist)
        .unwrap_or(UNKNOWN_ARTIST)
        .to_string()
}

fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// exFAT / FAT / Windows で使えない文字を全角に置き換え、名前として使える形にする。
pub fn sanitize_component(name: &str) -> String {
    let mut s: String = name
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '\\' => '＼',
            '/' => '／',
            ':' => '：',
            '*' => '＊',
            '?' => '？',
            '"' => '＂',
            '<' => '＜',
            '>' => '＞',
            '|' => '｜',
            c => c,
        })
        .collect();
    s = trim_name(&s);
    if s.chars().count() > MAX_COMPONENT_CHARS {
        s = trim_name(&s.chars().take(MAX_COMPONENT_CHARS).collect::<String>());
    }
    if s.is_empty() {
        s = "_".to_string();
    }
    if is_reserved(&s) {
        s.push('_');
    }
    s
}

/// 前後の空白と、最後のピリオドを取る（Windows は名前の最後のピリオドと空白を許さない）。
fn trim_name(s: &str) -> String {
    s.trim().trim_end_matches(['.', ' ']).to_string()
}

/// ファイル名用。拡張子を残したまま長さを切る。
pub fn sanitize_file_name(stem: &str, ext: &str) -> String {
    let budget = MAX_COMPONENT_CHARS.saturating_sub(ext.chars().count() + 1);
    let mut base = sanitize_component(stem);
    if base.chars().count() > budget {
        base = trim_name(&base.chars().take(budget).collect::<String>());
    }
    if ext.is_empty() {
        base
    } else {
        format!("{base}.{ext}")
    }
}

/// Windows の予約名（CON、NUL、COM1 など）。拡張子付きでも使えない。
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let b = stem.as_bytes();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && b.len() == 4
            && (b'1'..=b'9').contains(&b[3]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(
        aa: Option<&str>,
        a: Option<&str>,
        al: Option<&str>,
        t: Option<&str>,
        tr: Option<u32>,
        d: Option<u32>,
    ) -> LayoutTags {
        LayoutTags {
            album_artist: aa.map(Into::into),
            artist: a.map(Into::into),
            album: al.map(Into::into),
            title: t.map(Into::into),
            track: tr,
            disc: d,
            compilation: false,
        }
    }

    fn path(t: &LayoutTags, stem: &str, ext: &str, multi: bool) -> String {
        device_path(t, stem, ext, multi, &LayoutOptions::default()).join("/")
    }

    #[test]
    fn standard_layout() {
        let t = tags(
            Some("宇多田ヒカル"),
            Some("宇多田ヒカル"),
            Some("BADモード"),
            Some("君に夢中"),
            Some(3),
            Some(1),
        );
        assert_eq!(
            path(&t, "x", "flac", false),
            "宇多田ヒカル/BADモード/03 君に夢中.flac"
        );
    }

    #[test]
    fn album_artist_wins_over_featured_artist() {
        let t = tags(
            Some("A"),
            Some("A feat. B"),
            Some("Album"),
            Some("Song"),
            Some(1),
            None,
        );
        assert_eq!(path(&t, "x", "mp3", false), "A/Album/01 Song.mp3");
    }

    #[test]
    fn falls_back_to_artist() {
        let t = tags(
            None,
            Some("Artist"),
            Some("Album"),
            Some("Song"),
            Some(10),
            None,
        );
        assert_eq!(path(&t, "x", "flac", false), "Artist/Album/10 Song.flac");
    }

    #[test]
    fn compilation_goes_to_various_artists() {
        let mut t = tags(
            None,
            Some("Someone"),
            Some("Hits"),
            Some("Song"),
            Some(2),
            None,
        );
        t.compilation = true;
        assert_eq!(
            path(&t, "x", "flac", false),
            "Various Artists/Hits/02 Song.flac"
        );
    }

    #[test]
    fn multi_disc_uses_prefix_not_folder() {
        let t = tags(Some("A"), None, Some("Box"), Some("Song"), Some(5), Some(2));
        assert_eq!(path(&t, "x", "flac", true), "A/Box/2-05 Song.flac");
        let t1 = tags(
            Some("A"),
            None,
            Some("Box"),
            Some("First"),
            Some(1),
            Some(1),
        );
        assert_eq!(path(&t1, "x", "flac", true), "A/Box/1-01 First.flac");
    }

    #[test]
    fn multi_disc_can_split_folders() {
        let t = tags(Some("A"), None, Some("Box"), Some("Song"), Some(5), Some(2));
        let p = device_path(
            &t,
            "x",
            "flac",
            true,
            &LayoutOptions {
                split_discs: true,
                ..Default::default()
            },
        )
        .join("/");
        assert_eq!(p, "A/Box/Disc 2/05 Song.flac");
    }

    #[test]
    fn missing_tags_go_to_unknown() {
        let t = LayoutTags::default();
        assert_eq!(
            path(&t, "track07", "mp3", false),
            "Unknown Artist/Unknown Album/track07.mp3"
        );
    }

    #[test]
    fn blank_tags_count_as_missing() {
        let t = tags(Some("  "), Some(""), Some(" "), None, None, None);
        assert_eq!(
            path(&t, "a", "ogg", false),
            "Unknown Artist/Unknown Album/a.ogg"
        );
    }

    #[test]
    fn invalid_characters_become_fullwidth() {
        let t = tags(
            Some("AC/DC"),
            None,
            Some("What? Why: \"Yes\""),
            Some("a*b<c>d|e\\f"),
            Some(1),
            None,
        );
        assert_eq!(
            path(&t, "x", "flac", false),
            "AC／DC/What？ Why： ＂Yes＂/01 a＊b＜c＞d｜e＼f.flac"
        );
    }

    #[test]
    fn trailing_dots_and_spaces_are_removed() {
        assert_eq!(sanitize_component("Vol. 1... "), "Vol. 1");
        assert_eq!(sanitize_component("..."), "_");
    }

    #[test]
    fn reserved_names_are_escaped() {
        assert_eq!(sanitize_component("CON"), "CON_");
        assert_eq!(sanitize_component("com1"), "com1_");
        assert_eq!(sanitize_component("COM0"), "COM0");
        assert_eq!(sanitize_component("Console"), "Console");
    }

    #[test]
    fn long_names_are_cut_but_keep_extension() {
        let long = "あ".repeat(300);
        let t = tags(Some(&long), None, Some("Al"), Some(&long), Some(1), None);
        let p = device_path(&t, "x", "flac", false, &LayoutOptions::default());
        assert_eq!(p[0].chars().count(), MAX_COMPONENT_CHARS);
        assert!(p[2].ends_with(".flac"));
        assert_eq!(p[2].chars().count(), MAX_COMPONENT_CHARS);
    }

    #[test]
    fn album_and_flat_layouts() {
        let t = tags(
            Some("A"),
            Some("A feat. B"),
            Some("Box"),
            Some("Song"),
            Some(5),
            Some(2),
        );
        let o = |folders| LayoutOptions {
            folders,
            ..Default::default()
        };
        assert_eq!(
            device_path(&t, "x", "flac", true, &o(FolderLayout::Album)).join("/"),
            "Box/2-05 Song.flac"
        );
        assert_eq!(
            device_path(&t, "x", "flac", true, &o(FolderLayout::Flat)).join("/"),
            "A feat. B - Song.flac"
        );
        let none = LayoutTags::default();
        assert_eq!(
            device_path(&none, "track07", "mp3", false, &o(FolderLayout::Flat)).join("/"),
            "Unknown Artist - track07.mp3"
        );
    }

    #[test]
    fn extension_is_normalized() {
        let t = tags(Some("A"), None, Some("B"), Some("C"), Some(1), None);
        assert_eq!(path(&t, "x", ".FLAC", false), "A/B/01 C.flac");
    }
}
