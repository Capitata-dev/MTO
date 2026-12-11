//! CD から取り込んだ音を FLAC に書く（libFLAC、https://github.com/xiph/flac）。
//!
//! 取り込みの流れ: OS ごとの読み取り（mto-device）→ [`FlacWriter`] → [`write_tags`]。
//! 書いている途中は `.mto-part` という名前にしておき、終わってから本当の名前にする。

use crate::layout::{self, LayoutOptions, LayoutTags};
use crate::musicbrainz::CdRelease;
use libflac_sys::*;
use lofty::config::WriteOptions;
use lofty::picture::{Picture, PictureType};
use lofty::tag::{Accessor, ItemKey, ItemValue, Tag, TagExt, TagItem, TagType};
use std::ffi::c_void;
use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// 取り込む1曲の情報（タグとファイル名に使う）。
#[derive(Debug, Clone, Default)]
pub struct RipMeta {
    pub album: String,
    pub album_artist: String,
    pub title: String,
    pub artist: String,
    pub track: u32,
    pub track_total: u32,
    pub disc: u32,
    pub disc_total: u32,
    pub date: Option<String>,
    pub release_id: Option<String>,
    pub recording_id: Option<String>,
    /// 並べ替え用の名前（「Yamamoto, Kohta」の形）。
    pub artist_sort: Option<String>,
    pub album_artist_sort: Option<String>,
    pub composers: Vec<String>,
    pub lyricists: Vec<String>,
    pub isrc: Option<String>,
    pub label: Option<String>,
    pub genre: Option<String>,
}

impl RipMeta {
    /// 調べた結果から、`number` 番目の曲の情報を作る。
    pub fn from_release(r: &CdRelease, number: u32) -> RipMeta {
        let t = r.tracks.iter().find(|t| t.number == number);
        RipMeta {
            album: r.title.clone(),
            // 2人以上の連名は「Various Artists」にまとめる。曲ごとのアーティストはそのまま。
            album_artist: if r.multiple_artists {
                layout::VARIOUS_ARTISTS.to_string()
            } else {
                r.artist.clone()
            },
            title: t
                .map(|t| t.title.clone())
                .unwrap_or_else(|| format!("Track {number:02}")),
            artist: t
                .map(|t| t.artist.clone())
                .unwrap_or_else(|| r.artist.clone()),
            track: number,
            track_total: r.tracks.len() as u32,
            disc: r.disc_number,
            disc_total: r.disc_total,
            date: r.date.clone(),
            release_id: Some(r.release_id.clone()),
            recording_id: t.and_then(|t| t.recording_id.clone()),
            artist_sort: t.and_then(|t| t.artist_sort.clone()),
            album_artist_sort: (!r.multiple_artists)
                .then(|| r.artist_sort.clone())
                .flatten(),
            composers: t.map(|t| t.composers.clone()).unwrap_or_default(),
            lyricists: t.map(|t| t.lyricists.clone()).unwrap_or_default(),
            isrc: t.and_then(|t| t.isrc.clone()),
            label: r.label.clone(),
            genre: r.genre.clone(),
        }
    }

    /// 調べられなかったときの仮の情報。`disc_id` の頭をアルバム名に入れて、盤ごとに分かれるようにする。
    pub fn unknown(disc_id: &str, number: u32, track_total: u32) -> RipMeta {
        RipMeta {
            album: format!("Audio CD {}", &disc_id[..disc_id.len().min(8)]),
            album_artist: layout::UNKNOWN_ARTIST.to_string(),
            title: format!("Track {number:02}"),
            artist: layout::UNKNOWN_ARTIST.to_string(),
            track: number,
            track_total,
            disc: 1,
            disc_total: 1,
            ..Default::default()
        }
    }

    /// ライブラリの中での置き場所（`アルバムアーティスト/アルバム/01 曲名.flac`）。
    pub fn library_path(&self, library: &Path) -> PathBuf {
        self.library_path_as(library, RipFormat::Flac)
    }

    /// `library_path` の、保存する形式を選べる版。
    pub fn library_path_as(&self, library: &Path, format: RipFormat) -> PathBuf {
        let tags = LayoutTags {
            album_artist: Some(self.album_artist.clone()),
            artist: Some(self.artist.clone()),
            album: Some(self.album.clone()),
            title: Some(self.title.clone()),
            track: Some(self.track),
            disc: Some(self.disc),
            compilation: false,
        };
        let parts = layout::device_path(
            &tags,
            &format!("Track {:02}", self.track),
            format.extension(),
            self.disc_total > 1,
            &LayoutOptions::default(),
        );
        parts.iter().fold(library.to_path_buf(), |p, c| p.join(c))
    }
}

/// 取り込んだ曲を保存する形式。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RipFormat {
    #[default]
    Flac,
    Wav,
}

impl RipFormat {
    pub fn extension(self) -> &'static str {
        match self {
            RipFormat::Flac => "flac",
            RipFormat::Wav => "wav",
        }
    }
}

/// CD の音（16bit・2ch・44.1kHz）をそのまま WAV にする。
pub struct WavWriter {
    out: Option<BufWriter<File>>,
    part: PathBuf,
    target: PathBuf,
}

impl WavWriter {
    /// `target` に書く準備をする。`total_frames` は 1ch あたりのサンプル数。
    pub fn create(target: &Path, total_frames: u64) -> io::Result<WavWriter> {
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut part = target.as_os_str().to_owned();
        part.push(".mto-part");
        let part = PathBuf::from(part);
        let mut out = BufWriter::with_capacity(1 << 20, File::create(&part)?);
        let data = (total_frames * 4) as u32;
        out.write_all(b"RIFF")?;
        out.write_all(&(36 + data).to_le_bytes())?;
        out.write_all(b"WAVEfmt ")?;
        out.write_all(&16u32.to_le_bytes())?;
        out.write_all(&1u16.to_le_bytes())?; // PCM
        out.write_all(&2u16.to_le_bytes())?;
        out.write_all(&44_100u32.to_le_bytes())?;
        out.write_all(&(44_100u32 * 4).to_le_bytes())?;
        out.write_all(&4u16.to_le_bytes())?;
        out.write_all(&16u16.to_le_bytes())?;
        out.write_all(b"data")?;
        out.write_all(&data.to_le_bytes())?;
        Ok(WavWriter {
            out: Some(out),
            part,
            target: target.to_path_buf(),
        })
    }

    /// CD から読んだままのバイト列（16bit リトルエンディアン、左右交互）を足す。
    pub fn write(&mut self, pcm: &[u8]) -> io::Result<()> {
        self.out
            .as_mut()
            .expect("書き終えたあとは書かない")
            .write_all(pcm)
    }

    /// 書き終えて本当の名前にする。
    pub fn finish(mut self) -> io::Result<PathBuf> {
        if let Some(mut out) = self.out.take() {
            out.flush()?;
        }
        std::fs::rename(&self.part, &self.target)?;
        Ok(self.target.clone())
    }
}

impl Drop for WavWriter {
    fn drop(&mut self) {
        self.out.take();
        if !self.target.exists() || self.part.exists() {
            let _ = std::fs::remove_file(&self.part);
        }
    }
}

/// FLAC か WAV か（保存先の拡張子で決める）。
enum AnyWriter {
    Flac(FlacWriter),
    Wav(WavWriter),
}

impl AnyWriter {
    fn create(target: &Path, total_frames: u64) -> io::Result<AnyWriter> {
        let wav = target
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
        Ok(if wav {
            AnyWriter::Wav(WavWriter::create(target, total_frames)?)
        } else {
            AnyWriter::Flac(FlacWriter::create(target, total_frames)?)
        })
    }
    fn write(&mut self, pcm: &[u8]) -> io::Result<()> {
        match self {
            AnyWriter::Flac(w) => w.write(pcm),
            AnyWriter::Wav(w) => w.write(pcm),
        }
    }
    fn finish(self) -> io::Result<PathBuf> {
        match self {
            AnyWriter::Flac(w) => w.finish(),
            AnyWriter::Wav(w) => w.finish(),
        }
    }
}

/// 書き出し先。libFLAC から呼ばれる。
struct Sink {
    out: BufWriter<File>,
    error: Option<io::Error>,
}

unsafe extern "C" fn write_cb(
    _: *const FLAC__StreamEncoder,
    buffer: *const FLAC__byte,
    bytes: usize,
    _: u32,
    _: u32,
    data: *mut c_void,
) -> FLAC__StreamEncoderWriteStatus {
    // SAFETY: data は FlacWriter が持つ Sink を指し、書き出しの間は生きている。
    let sink = unsafe { &mut *(data as *mut Sink) };
    let slice = unsafe { std::slice::from_raw_parts(buffer, bytes) };
    match sink.out.write_all(slice) {
        Ok(()) => FLAC__STREAM_ENCODER_WRITE_STATUS_OK,
        Err(e) => {
            sink.error = Some(e);
            FLAC__STREAM_ENCODER_WRITE_STATUS_FATAL_ERROR
        }
    }
}

unsafe extern "C" fn seek_cb(
    _: *const FLAC__StreamEncoder,
    offset: FLAC__uint64,
    data: *mut c_void,
) -> FLAC__StreamEncoderSeekStatus {
    let sink = unsafe { &mut *(data as *mut Sink) };
    match sink.out.seek(SeekFrom::Start(offset)) {
        Ok(_) => FLAC__STREAM_ENCODER_SEEK_STATUS_OK,
        Err(e) => {
            sink.error = Some(e);
            FLAC__STREAM_ENCODER_SEEK_STATUS_ERROR
        }
    }
}

unsafe extern "C" fn tell_cb(
    _: *const FLAC__StreamEncoder,
    offset: *mut FLAC__uint64,
    data: *mut c_void,
) -> FLAC__StreamEncoderTellStatus {
    let sink = unsafe { &mut *(data as *mut Sink) };
    match sink.out.stream_position() {
        Ok(p) => {
            unsafe { *offset = p };
            FLAC__STREAM_ENCODER_TELL_STATUS_OK
        }
        Err(e) => {
            sink.error = Some(e);
            FLAC__STREAM_ENCODER_TELL_STATUS_ERROR
        }
    }
}

/// CD の音（16bit・2ch・44.1kHz）を FLAC にする。
pub struct FlacWriter {
    enc: *mut FLAC__StreamEncoder,
    sink: Box<Sink>,
    part: PathBuf,
    target: PathBuf,
    samples: Vec<i32>,
    finished: bool,
}

impl FlacWriter {
    /// `target` に書く準備をする。`total_frames` は 1ch あたりのサンプル数（分かっていれば）。
    pub fn create(target: &Path, total_frames: u64) -> io::Result<FlacWriter> {
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut part = target.as_os_str().to_owned();
        part.push(".mto-part");
        let part = PathBuf::from(part);
        let sink = Box::new(Sink {
            out: BufWriter::with_capacity(1 << 20, File::create(&part)?),
            error: None,
        });
        let enc = unsafe { FLAC__stream_encoder_new() };
        if enc.is_null() {
            return Err(io::Error::other("FLAC の書き出しを始められません"));
        }
        let mut w = FlacWriter {
            enc,
            sink,
            part,
            target: target.to_path_buf(),
            samples: Vec::new(),
            finished: false,
        };
        let ok = unsafe {
            FLAC__stream_encoder_set_channels(enc, 2) != 0
                && FLAC__stream_encoder_set_bits_per_sample(enc, 16) != 0
                && FLAC__stream_encoder_set_sample_rate(enc, 44_100) != 0
                && FLAC__stream_encoder_set_compression_level(enc, 8) != 0
                // 書いたものを読み戻して確かめる（libFLAC の verify）。
                && FLAC__stream_encoder_set_verify(enc, 1) != 0
                && FLAC__stream_encoder_set_total_samples_estimate(enc, total_frames) != 0
        };
        if !ok {
            return Err(io::Error::other("FLAC の設定に失敗しました"));
        }
        let data = &mut *w.sink as *mut Sink as *mut c_void;
        let status = unsafe {
            FLAC__stream_encoder_init_stream(
                enc,
                Some(write_cb),
                Some(seek_cb),
                Some(tell_cb),
                None,
                data,
            )
        };
        if status != FLAC__STREAM_ENCODER_INIT_STATUS_OK {
            return Err(io::Error::other(format!(
                "FLAC の書き出しを始められません（{status}）"
            )));
        }
        Ok(w)
    }

    /// CD から読んだままのバイト列（16bit リトルエンディアン、左右交互）を足す。
    pub fn write(&mut self, pcm: &[u8]) -> io::Result<()> {
        self.samples.clear();
        self.samples.extend(
            pcm.as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b) as i32),
        );
        let frames = (self.samples.len() / 2) as u32;
        let ok = unsafe {
            FLAC__stream_encoder_process_interleaved(self.enc, self.samples.as_ptr(), frames)
        };
        if ok == 0 {
            return Err(self.error("FLAC に書けません"));
        }
        Ok(())
    }

    /// 書き終える。読み戻しの確かめが通ったら本当の名前にする。
    pub fn finish(mut self) -> io::Result<PathBuf> {
        let ok = unsafe { FLAC__stream_encoder_finish(self.enc) };
        self.finished = true;
        if ok == 0 {
            return Err(self.error("FLAC を書き終えられません"));
        }
        self.sink.out.flush()?;
        drop(std::mem::replace(
            &mut self.sink.out,
            BufWriter::new(File::open(&self.part)?),
        ));
        std::fs::rename(&self.part, &self.target)?;
        Ok(self.target.clone())
    }

    fn error(&mut self, what: &str) -> io::Error {
        if let Some(e) = self.sink.error.take() {
            return e;
        }
        let state = unsafe { FLAC__stream_encoder_get_state(self.enc) };
        io::Error::other(format!("{what}（libFLAC の状態 {state}）"))
    }
}

impl Drop for FlacWriter {
    fn drop(&mut self) {
        unsafe {
            if !self.finished {
                FLAC__stream_encoder_finish(self.enc);
            }
            FLAC__stream_encoder_delete(self.enc);
        }
        if !self.target.exists() || self.part.exists() {
            let _ = std::fs::remove_file(&self.part);
        }
    }
}

/// 読めなかった場所。[`rip_track`] のエラー（`io::Error`）の中身として返す。
#[derive(Debug)]
pub struct Unreadable {
    /// 曲番号。
    pub track: u8,
    /// 曲の頭から何秒の所か。
    pub seconds: f64,
    /// ドライブが返したエラー。
    pub detail: String,
}

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.seconds as u32;
        write!(
            f,
            "{} 曲目の {}:{:02} 付近を読めません: {}",
            self.track,
            s / 60,
            s % 60,
            self.detail
        )
    }
}

impl std::error::Error for Unreadable {}

impl Unreadable {
    /// `rip_track` のエラーが読めなかったことによるものなら、その場所。
    pub fn of(e: &io::Error) -> Option<&Unreadable> {
        e.get_ref().and_then(|i| i.downcast_ref::<Unreadable>())
    }
}

/// CD のセクタを読むもの。OS ごとの実装は mto-device にある。
pub trait SectorSource {
    /// `lba` から `count` セクタ（1セクタ 2352 バイト）を `buf` に読む。
    fn read_sectors(&mut self, lba: u32, count: u32, buf: &mut [u8]) -> io::Result<()>;
}

/// 一度に読むセクタ数（約 60KB）。多くのドライブが一度に受け付ける量に収まる。
const CHUNK_SECTORS: u32 = 26;
/// 読めなかったときに、1セクタずつ試し直す回数。
const RETRIES: u32 = 5;

/// 1曲を読んで FLAC（`target` の拡張子が `.wav` なら WAV）にする。読めないセクタを無音で埋めることはせず、失敗として返す。
/// `progress(読んだセクタ, 全セクタ)`。`cancel()` が true になったら途中でやめる（書きかけは消す）。
pub fn rip_track(
    src: &mut dyn SectorSource,
    toc: &crate::discid::Toc,
    number: u8,
    target: &Path,
    cancel: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u32, u32),
) -> io::Result<PathBuf> {
    use crate::discid::{SAMPLES_PER_SECTOR, SECTOR_BYTES};
    let (start, end) = toc
        .track_range(number)
        .ok_or_else(|| io::Error::other(format!("{number} 曲目はありません")))?;
    let total = end - start;
    let mut w = AnyWriter::create(target, total as u64 * SAMPLES_PER_SECTOR as u64)?;
    let mut buf = vec![0u8; CHUNK_SECTORS as usize * SECTOR_BYTES];
    let mut lba = start;
    while lba < end {
        if cancel() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "中断しました"));
        }
        let n = CHUNK_SECTORS.min(end - lba);
        let bytes = n as usize * SECTOR_BYTES;
        if src.read_sectors(lba, n, &mut buf[..bytes]).is_err() {
            // まとめて読めなければ、1セクタずつ何度か試す。
            for i in 0..n {
                let one = &mut buf[i as usize * SECTOR_BYTES..(i as usize + 1) * SECTOR_BYTES];
                let mut last = None;
                for _ in 0..RETRIES {
                    match src.read_sectors(lba + i, 1, one) {
                        Ok(()) => {
                            last = None;
                            break;
                        }
                        Err(e) => last = Some(e),
                    }
                }
                if let Some(e) = last {
                    return Err(io::Error::new(
                        e.kind(),
                        Unreadable {
                            track: number,
                            seconds: (lba + i - start) as f64 / 75.0,
                            detail: e.to_string(),
                        },
                    ));
                }
            }
        }
        w.write(&buf[..bytes])?;
        lba += n;
        progress(lba - start, total);
    }
    w.finish()
}

/// 取り込んだ曲にタグとジャケットを書く。FLAC は Vorbis コメント、
/// WAV は ID3v2 と RIFF INFO（UTF-8。INFO はジャケットなしの主な項目だけ）。
pub fn write_tags(path: &Path, meta: &RipMeta, cover: Option<&[u8]>) -> io::Result<()> {
    let wav = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
    let mut tag = Tag::new(if wav {
        TagType::Id3v2
    } else {
        TagType::VorbisComments
    });
    tag.set_title(meta.title.clone());
    tag.set_artist(meta.artist.clone());
    tag.set_album(meta.album.clone());
    tag.insert_text(ItemKey::AlbumArtist, meta.album_artist.clone());
    tag.set_track(meta.track);
    tag.set_track_total(meta.track_total);
    tag.set_disk(meta.disc);
    tag.set_disk_total(meta.disc_total);
    if let Some(d) = &meta.date {
        tag.insert_text(ItemKey::RecordingDate, d.clone());
    }
    if let Some(id) = &meta.release_id {
        tag.insert_text(ItemKey::MusicBrainzReleaseId, id.clone());
    }
    if let Some(id) = &meta.recording_id {
        tag.insert_text(ItemKey::MusicBrainzRecordingId, id.clone());
    }
    let one = [
        (ItemKey::TrackArtistSortOrder, &meta.artist_sort),
        (ItemKey::AlbumArtistSortOrder, &meta.album_artist_sort),
        (ItemKey::Isrc, &meta.isrc),
        (ItemKey::Label, &meta.label),
        (ItemKey::Genre, &meta.genre),
    ];
    for (key, value) in one {
        if let Some(v) = value {
            tag.insert_text(key, v.clone());
        }
    }
    // 作曲者・作詞者は1人ずつ別の項目にする（Vorbis コメントの決まり）。
    for (key, people) in [
        (ItemKey::Composer, &meta.composers),
        (ItemKey::Lyricist, &meta.lyricists),
    ] {
        for p in people {
            tag.push(TagItem::new(key, ItemValue::Text(p.clone())));
        }
    }
    if let Some(bytes) = cover
        && let Ok(mut pic) = Picture::from_reader(&mut &bytes[..])
    {
        pic.set_pic_type(PictureType::CoverFront);
        tag.push_picture(pic);
    }
    tag.save_to_path(path, WriteOptions::default())
        .map_err(io::Error::other)?;
    if wav {
        let mut items: Vec<([u8; 4], String)> = vec![
            (*b"INAM", meta.title.clone()),
            (*b"IART", meta.artist.clone()),
            (*b"IPRD", meta.album.clone()),
            (*b"ITRK", meta.track.to_string()),
        ];
        if let Some(d) = &meta.date {
            items.push((*b"ICRD", d.clone()));
        }
        if let Some(g) = &meta.genre {
            items.push((*b"IGNR", g.clone()));
        }
        items.retain(|(_, v)| !v.is_empty());
        crate::riff::write_info(path, &items, encoding_rs::UTF_8)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::file::{AudioFile, TaggedFileExt};

    #[test]
    fn writes_a_flac_that_lofty_can_read() {
        let dir = std::env::temp_dir().join(format!("mto-rip-{}", uuid::Uuid::new_v4()));
        let meta = RipMeta {
            album: "アルバム".into(),
            album_artist: "歌手".into(),
            title: "一曲目".into(),
            artist: "歌手".into(),
            track: 1,
            track_total: 3,
            disc: 1,
            disc_total: 1,
            ..Default::default()
        };
        let path = meta.library_path(&dir);
        assert!(path.ends_with("歌手/アルバム/01 一曲目.flac"));

        // 1 秒ぶんの小さな音（CD 75 セクタ）。
        let mut pcm = Vec::new();
        for i in 0..44_100i32 {
            let v = (((i as f32) * 0.05).sin() * 3000.0) as i16;
            pcm.extend_from_slice(&v.to_le_bytes());
            pcm.extend_from_slice(&(-v).to_le_bytes());
        }
        let mut w = FlacWriter::create(&path, 44_100).unwrap();
        for chunk in pcm.chunks(2352 * 20) {
            w.write(chunk).unwrap();
        }
        let written = w.finish().unwrap();
        write_tags(&written, &meta, None).unwrap();

        let f = lofty::read_from_path(&written).unwrap();
        assert_eq!(f.properties().sample_rate(), Some(44_100));
        assert_eq!(f.properties().duration().as_millis(), 1000);
        let tag = f.primary_tag().unwrap();
        assert_eq!(tag.title().as_deref(), Some("一曲目"));
        assert_eq!(tag.track_total(), Some(3));
        assert!(!written.with_extension("flac.mto-part").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// まとめて読むと失敗し、1セクタずつなら2回目で読めるドライブのまね。
    struct Flaky {
        fails: std::collections::HashMap<u32, u32>,
    }

    impl SectorSource for Flaky {
        fn read_sectors(&mut self, lba: u32, count: u32, buf: &mut [u8]) -> io::Result<()> {
            if count > 1 && (lba..lba + count).any(|s| self.fails.contains_key(&s)) {
                return Err(io::Error::other("まとめては読めない"));
            }
            if let Some(left) = self.fails.get_mut(&lba)
                && *left > 0
            {
                *left -= 1;
                return Err(io::Error::other("読めない"));
            }
            for (i, b) in buf.iter_mut().enumerate() {
                *b = ((lba as usize * 7 + i) % 251) as u8;
            }
            Ok(())
        }
    }

    #[test]
    fn rip_retries_sector_by_sector_and_cancels_cleanly() {
        use crate::discid::Toc;
        let dir = std::env::temp_dir().join(format!("mto-rip-{}", uuid::Uuid::new_v4()));
        let toc = Toc {
            first_track: 1,
            last_track: 2,
            starts: vec![0, 100],
            lead_out: 160,
        };
        let mut src = Flaky {
            fails: [(130, 2)].into_iter().collect(),
        };

        let target = dir.join("02.flac");
        let mut seen = 0;
        let out = rip_track(&mut src, &toc, 2, &target, &|| false, &mut |done, _| {
            seen = done
        })
        .unwrap();
        assert_eq!(seen, 60);
        let f = lofty::read_from_path(&out).unwrap();
        assert_eq!(f.properties().duration().as_millis(), 800); // 60 セクタ = 0.8 秒

        // 読めないままなら失敗し、書きかけは残らない。
        let mut bad = Flaky {
            fails: [(10, 99)].into_iter().collect(),
        };
        let t1 = dir.join("01.flac");
        let e = rip_track(&mut bad, &toc, 1, &t1, &|| false, &mut |_, _| {}).unwrap_err();
        // どこを読めなかったかが分かる（セクタ 10 = 曲の頭から 10/75 秒）。
        let at = Unreadable::of(&e).expect("読めなかった場所");
        assert_eq!(at.track, 1);
        assert!((at.seconds - 10.0 / 75.0).abs() < 1e-9);
        assert!(!t1.exists());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        // WAV でも書ける。
        let w = dir.join("02.wav");
        let out = rip_track(&mut src, &toc, 2, &w, &|| false, &mut |_, _| {}).unwrap();
        let meta = RipMeta {
            title: "曲".into(),
            artist: "歌手".into(),
            album: "盤".into(),
            track: 2,
            ..Default::default()
        };
        write_tags(&out, &meta, None).unwrap();
        let f = lofty::read_from_path(&out).unwrap();
        assert_eq!(f.properties().duration().as_millis(), 800);
        let info = crate::riff::read_info(&out).unwrap().expect("INFO");
        assert_eq!(info.title.as_deref(), Some("曲"));
        std::fs::remove_file(&out).unwrap();

        // 中断しても書きかけは残らない。
        assert!(rip_track(&mut src, &toc, 1, &t1, &|| true, &mut |_, _| {}).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
