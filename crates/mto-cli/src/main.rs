//! `mto` コマンド（試作）。
//!
//! ```text
//! mto devices
//! mto link <USB の送り先> phonelink:<機種名>  … モバイル連携のフォルダを、登録済みの機器と結び付ける
//! mto link mtp:<機種名> aoa:<シリアル番号>     … AOA のスマホ側アプリに、MTP で登録した機器の目印と記録を写す
//! mto sync <ライブラリのフォルダ> <送り先> [--music-dir Music] [--dry-run]
//!          [--device android|dap|dap-dsd|mp3] [--preset original|flac|mp3|opus]
//!          [--info-encoding utf-8|source|shift-jis|none] [--ffmpeg <ffmpeg.exe>] [--list]
//! mto cd drives                            … CD ドライブの一覧
//! mto cd info [A:] [--no-lookup]           … 入っている CD の目次と、MusicBrainz で調べた曲名
//! mto cd rip <ライブラリ> [--drive A:] [--release 番号] [--tracks 1,3] [--no-lookup]
//!                                          … FLAC で取り込む（アルバムアーティスト/アルバム/01 曲名.flac）
//! mto dev-make-library <フォルダ>         … 試験用のライブラリ（タグ付きの短い WAV）を作る
//! mto dev-cleanup <送り先> <音楽フォルダ>   … 試験で作った音楽フォルダと .mto を消す
//! ```
//!
//! 送り先は `F:` のようなドライブか、`mtp:Pixel 7a` のような MTP 機器の名前（一部でよい）、
//! `phonelink:Pixel 7a` のようなモバイル連携のスマホの名前（docs/device-connections.md）、
//! `aoa:<シリアル番号>` の AOA でつなぐスマホ（docs/aoa-route.md。スマホ側に MTO のアプリが要る）。

use mto_core::format::{self, Capability, Preset};
use mto_core::layout::LayoutOptions;
use mto_core::pc_manifest::PcManifest;
use mto_core::settings::{Settings, phone_link_key};
use mto_core::storage::{DeviceStorage, SyncWait, WaitReply, split_path};
use mto_core::sync::{self, Action, Manifest, Progress};
use mto_core::transcode::{Ffmpeg, TranscodeCache};
use mto_core::{library, marker};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("devices") => devices(),
        Some("link") => link_cmd(&args[1..]),
        Some("sync") => sync_cmd(&args[1..]),
        Some("cd") => cd_cmd(&args[1..]),
        Some("dev-make-library") => match args.get(1) {
            Some(dir) => make_library(dir),
            None => Err("フォルダを指定してください".into()),
        },
        Some("dev-cleanup") => cleanup(&args[1..]),
        Some("dev-retag") => dev_retag(&args[1..]),
        Some("dev-aoa-ls") => dev_aoa_ls(&args[1..]),
        Some("dev-aoa-rm") => dev_aoa_rm(&args[1..]),
        _ => {
            eprintln!(
                "使い方:\n  mto devices\n  mto link <USB の送り先> phonelink:<機種名>\n  mto link mtp:<機種名> aoa:<シリアル番号>\n  mto sync <ライブラリ> <送り先> [--music-dir Music] [--dry-run] [--device android|dap|dap-dsd|mp3] [--preset original|flac|mp3|opus] [--info-encoding utf-8|source|shift-jis|none] [--upsample 192000] [--ffmpeg <パス>] [--list]\n  mto dev-make-library <フォルダ>\n  mto dev-cleanup <送り先> <音楽フォルダ>"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("失敗: {e}");
            ExitCode::FAILURE
        }
    }
}

fn gb(b: u64) -> String {
    format!("{:.2} GB", b as f64 / 1e9)
}

fn mb(b: u64) -> String {
    format!("{:.1} MB", b as f64 / 1_048_576.0)
}

#[cfg(windows)]
fn devices() -> Res<()> {
    use mto_device::{msc, mtp};
    for v in msc::list_volumes()
        .into_iter()
        .filter(|v| v.kind == msc::DriveKind::Removable)
    {
        println!(
            "{}  ドライブ  {}  {} 空き",
            v.root.trim_end_matches('\\'),
            v.file_system,
            gb(v.free_bytes)
        );
    }
    for d in mtp::list_devices()? {
        if d.pnp_id.to_ascii_lowercase().contains("usbstor") {
            continue;
        }
        let storages = mtp::Device::open(&d.pnp_id)
            .and_then(|dev| dev.storages())
            .unwrap_or_default();
        if storages.is_empty() {
            println!(
                "mtp:{}  （保存領域が見えません。画面ロックを解除し、USB を「ファイル転送」に）",
                d.friendly_name
            );
        }
        for s in storages {
            println!(
                "mtp:{}  {}  {} 空き",
                d.friendly_name,
                s.name,
                gb(s.free_bytes)
            );
        }
    }
    for p in mto_device::aoa::list_phones() {
        println!(
            "aoa:{}  AOA{}  {}",
            p.serial,
            if p.accessory {
                "（アクセサリーモード）"
            } else {
                ""
            },
            p.product
        );
    }
    let settings = Settings::load_from(&Settings::default_path())?;
    for r in mto_device::phonelink::list_roots() {
        let linked = match settings.links.get(&phone_link_key(&r.folder)) {
            Some(id) => match settings.devices.get(id) {
                Some(d) => format!("「{}」と同じ機器", d.name),
                None => format!("機器 {id} と同じ"),
            },
            None => "まだ結び付けていません（mto link）".into(),
        };
        println!(
            "phonelink:{}  モバイル連携  {}  C: の空き {}",
            r.name,
            linked,
            mto_device::msc::free_bytes("C:\\")
                .map(gb)
                .unwrap_or_else(|| "不明".into())
        );
    }
    Ok(())
}

/// `phonelink:<名前の一部>` のスマホを探す。
#[cfg(windows)]
fn find_phone_link(name: &str) -> Res<mto_device::phonelink::PhoneLinkRoot> {
    mto_device::phonelink::list_roots()
        .into_iter()
        .find(|r| r.name.to_lowercase().contains(&name.to_lowercase()))
        .ok_or_else(|| {
            format!(
                "モバイル連携のスマホ「{name}」が見つかりません。スマホ連携で「エクスプローラーにモバイルデバイスを表示」をオンにしてください"
            )
            .into()
        })
}

/// モバイル連携のフォルダを、USB で登録した機器と結び付ける。
/// モバイル連携からは `.mto` が見えないので、どの機器かはこの結び付けで決める。
#[cfg(windows)]
fn link_cmd(args: &[String]) -> Res<()> {
    let wired = args
        .first()
        .ok_or("USB でつないだ送り先を指定してください（mtp:Pixel 7a など）")?;
    if let Some(serial) = args.get(1).and_then(|a| a.strip_prefix("aoa:")) {
        return link_aoa(wired, serial);
    }
    let name = args
        .get(1)
        .and_then(|a| a.strip_prefix("phonelink:"))
        .ok_or("2つ目にモバイル連携の送り先（phonelink:Pixel 7a）か AOA の送り先（aoa:<シリアル番号>）を指定してください")?;
    if wired.starts_with("phonelink:") {
        return Err("1つ目は USB でつないだ送り先にしてください".into());
    }
    let root = find_phone_link(name)?;
    let storage = open_target(wired)?;
    let m = marker::read_marker(storage.as_ref())?
        .ok_or("この機器はまだ登録されていません。先に USB で一度同期してください")?;
    if PcManifest::load(&PcManifest::path_for(&m.id))?.is_none() {
        return Err(
            "この PC にこの機器の同期の記録がありません。先に USB で一度同期してください".into(),
        );
    }
    let path = Settings::default_path();
    let mut settings = Settings::load_from(&path)?;
    settings
        .links
        .insert(phone_link_key(&root.folder), m.id.clone());
    settings.save_to(&path)?;
    println!(
        "結び付けました: {} ＝ phonelink:{}（機器の ID {}）",
        storage.label(),
        root.name,
        m.id
    );
    if !storage
        .label()
        .to_lowercase()
        .contains(&root.name.to_lowercase())
    {
        println!("注意: 名前が違います。同じスマホか確かめてください。");
    }
    Ok(())
}

/// MTP で登録した機器の目印と同期の記録を、AOA のスマホ側アプリの `.mto` に写す。
/// こうすると、AOA でも同じ機器として扱い、MTP で入れた曲を MTO の曲として扱える。
#[cfg(windows)]
fn link_aoa(wired: &str, serial: &str) -> Res<()> {
    if !wired.starts_with("mtp:") {
        return Err("1つ目は MTP の送り先にしてください（mtp:Pixel 7a）".into());
    }
    // MTP と AOA は同時に使えないので、先に MTP から読んでおく。
    let (m, manifest) = {
        let storage = open_target(wired)?;
        let m = marker::read_marker(storage.as_ref())?
            .ok_or("この機器はまだ登録されていません。先に MTP で一度同期してください")?;
        (m, Manifest::load(storage.as_ref())?)
    };
    let aoa = open_target(&format!("aoa:{serial}"))?;
    if let Some(old) = marker::read_marker(aoa.as_ref())?
        && old.id != m.id
    {
        println!("スマホ側アプリの目印（{}）を置き換えます", old.id);
    }
    marker::write_marker(aoa.as_ref(), &m)?;
    manifest.save(aoa.as_ref())?;
    println!(
        "結び付けました: {wired} ＝ {}（機器の ID {}、記録 {} 曲）",
        aoa.label(),
        m.id,
        manifest.files.len()
    );
    Ok(())
}

/// 送り先の文字列から保存領域を開く。
#[cfg(windows)]
fn open_target(target: &str) -> Res<Box<dyn DeviceStorage>> {
    use mto_device::storage::{DriveStorage, MtpStorage};
    use mto_device::{msc, mtp};
    if let Some(name) = target.strip_prefix("phonelink:") {
        return Ok(Box::new(mto_device::phonelink::PhoneLinkStorage::new(
            find_phone_link(name)?,
        )));
    }
    if let Some(serial) = target.strip_prefix("aoa:") {
        println!(
            "AOA に切り替えてつなぎます（初めてのときは、スマホで MTO のアプリを選んでください）"
        );
        let s = mto_device::aoa::connect_paired(serial)?;
        let i = s.phone_info();
        println!(
            "スマホ: {} {}  Android {}  MTO アプリ {}",
            i.manufacturer, i.model, i.android, i.app
        );
        if !i.read_media {
            println!(
                "注意: スマホ側アプリに音楽の読み取りの許可がありません。ほかの経路で入れた曲が見えないので、アプリを開いて許可してください"
            );
        }
        return Ok(Box::new(s));
    }
    if let Some(name) = target.strip_prefix("mtp:") {
        let info = mtp::list_devices()?
            .into_iter()
            .filter(|d| !d.pnp_id.to_ascii_lowercase().contains("usbstor"))
            .find(|d| {
                d.friendly_name
                    .to_lowercase()
                    .contains(&name.to_lowercase())
            })
            .ok_or_else(|| format!("MTP 機器「{name}」が見つかりません"))?;
        let dev = mtp::Device::open(&info.pnp_id)?;
        let storage = dev.storages()?.into_iter().next().ok_or(
            "保存領域が見えません。画面ロックを解除し、USB を「ファイル転送」にしてください",
        )?;
        return Ok(Box::new(MtpStorage::new(
            dev,
            &storage,
            &info.friendly_name,
        )));
    }
    let letter = target.trim_end_matches(['\\', ':']).to_ascii_uppercase();
    let vol = msc::list_volumes()
        .into_iter()
        .find(|v| v.root.trim_end_matches(['\\', ':']) == letter)
        .ok_or_else(|| format!("ドライブ {target} が見つかりません"))?;
    if vol.kind != msc::DriveKind::Removable {
        return Err(format!(
            "{} は取り外せるドライブではありません。内蔵ドライブには送りません",
            vol.root
        )
        .into());
    }
    let label = if vol.label.is_empty() {
        vol.root.clone()
    } else {
        format!("{} ({})", vol.label, vol.root)
    };
    Ok(Box::new(DriveStorage::new(&vol.root, label)))
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

#[cfg(windows)]
fn sync_cmd(args: &[String]) -> Res<()> {
    let library_dir = args
        .first()
        .ok_or("ライブラリのフォルダを指定してください")?;
    let target = args
        .get(1)
        .ok_or("送り先を指定してください（F: や mtp:Pixel 7a、aoa:<シリアル番号>）")?;
    let music_dir = split_path(flag_value(args, "--music-dir").unwrap_or("Music"));
    let dry_run = args.iter().any(|a| a == "--dry-run");
    // 機器の種類（鳴らせる形式）。指定がなければ、MTP は Android スマホ、ドライブは DAP とみなす。
    let wireless = target.starts_with("phonelink:");
    let device_kind = flag_value(args, "--device").unwrap_or(
        if target.starts_with("mtp:") || target.starts_with("aoa:") || wireless {
            "android"
        } else {
            "dap"
        },
    );
    let cap = match device_kind {
        "android" => Capability::android(),
        "dap" => Capability::dap(),
        "dap-dsd" => Capability::dap_dsd(),
        "mp3" => Capability::mp3_player(),
        other => {
            return Err(format!(
                "--device は android / dap / dap-dsd / mp3 のどれかです（{other}）"
            )
            .into());
        }
    };
    let preset_name = flag_value(args, "--preset").unwrap_or("original");
    let preset = Preset::parse(preset_name)
        .ok_or("--preset は original / flac / mp3 / opus のどれかです")?;
    // WAV の RIFF INFO の文字コード（タグを書き直す曲だけ）。既定は UTF-8。
    let info = match flag_value(args, "--info-encoding") {
        None => format::InfoEncoding::default(),
        Some(s) => format::InfoEncoding::parse(s)
            .ok_or("--info-encoding は utf-8 / source / shift-jis / none のどれかです")?,
    };

    // アップサンプリングの上限（例: --upsample 192000）。可逆の曲を FLAC で送るときだけ上げる。
    let upsample = match flag_value(args, "--upsample") {
        None => None,
        Some(s) => Some(
            s.parse::<u32>()
                .ok()
                .filter(|r| *r >= 44_100)
                .ok_or("--upsample はサンプルレートの数字です（例: 192000）")?,
        ),
    };

    let t = Instant::now();
    let lib = library::scan(Path::new(library_dir));
    println!(
        "ライブラリ: {} 曲（{}）  読み込み {:.1} 秒",
        lib.tracks.len(),
        library_dir,
        t.elapsed().as_secs_f64()
    );
    for (p, e) in &lib.errors {
        println!("  読めなかった: {} — {e}", p.display());
    }

    let storage = open_target(target)?;
    println!(
        "送り先: {}  {} {}",
        storage.label(),
        if wireless { "C: の空き" } else { "空き" },
        storage
            .free_bytes()
            .map(gb)
            .unwrap_or_else(|| "不明".into())
    );
    // 同期の記録（manifest）。有線は機器の `.mto` から読み、PC 側にも控えを持つ。
    // モバイル連携は `.mto` が見えないので、PC 側の控えだけを使う（docs/device-connections.md）。
    let mut pc: Option<(std::path::PathBuf, PcManifest)> = None;
    let mut manifest;
    if wireless {
        let root = find_phone_link(target.trim_start_matches("phonelink:"))?;
        let settings = Settings::load_from(&Settings::default_path())?;
        let id = settings
            .links
            .get(&phone_link_key(&root.folder))
            .cloned()
            .ok_or_else(|| {
                format!(
                    "「{}」をどの機器か決められません。初めての機器はモバイル連携だけでは登録しません。USB でつないで一度同期してから、mto link <USB の送り先> phonelink:{} を実行してください",
                    root.name, root.name
                )
            })?;
        println!("機器の ID: {id}（覚えておいた経路から）");
        let path = PcManifest::path_for(&id);
        let p = PcManifest::load(&path)?
            .ok_or("この PC に同期の記録がありません。先に USB で一度同期してください")?;
        manifest = p.current.clone();
        pc = Some((path, p));
    } else {
        // --dry-run のときは機器に何も書かない（目印も作らない）。
        let id = if dry_run {
            match marker::read_marker(storage.as_ref())? {
                Some(m) => {
                    println!("機器の ID: {}", m.id);
                    Some(m.id)
                }
                None => {
                    println!("機器の ID: まだありません（実際に送るときに登録します）");
                    None
                }
            }
        } else {
            let (m, created) = marker::ensure_marker(storage.as_ref())?;
            println!(
                "機器の ID: {}{}",
                m.id,
                if created { "（新しく登録）" } else { "" }
            );
            Some(m.id)
        };
        manifest = Manifest::load(storage.as_ref())?;
        if let Some(id) = id {
            let path = PcManifest::path_for(&id);
            // 控えが壊れていたら作り直す（機器の記録が正）。
            let p = PcManifest::load(&path).ok().flatten();
            if let Some(p) = &p
                && p.has_pending()
            {
                println!("ワイヤレスで送った分の記録を、この機器の記録にまとめます");
                manifest = p.apply_to(&manifest);
            }
            pc = Some((path, p.unwrap_or_default()));
        }
    }
    println!(
        "音楽フォルダ: {}",
        if music_dir.is_empty() {
            "（いちばん上）".into()
        } else {
            music_dir.join("/")
        }
    );

    let t = Instant::now();
    println!("機器の種類: {device_kind}  プリセット: {preset_name}");
    let plan = sync::plan(
        &lib,
        storage.as_ref(),
        &manifest,
        &music_dir,
        &LayoutOptions::default(),
        |t| format::decide_full(t, preset, &cap, info, upsample),
    )?;
    println!(
        "計画: 送る {} / 送り直す {} / 記録だけ足す {} / 入っている {} / 手で入れたファイルがあるので飛ばす {}  （{:.1} 秒）",
        plan.count(&Action::Copy),
        plan.count(&Action::Update),
        plan.count(&Action::Adopt),
        plan.count(&Action::Skip),
        plan.count(&Action::Conflict),
        t.elapsed().as_secs_f64()
    );
    for i in plan.items.iter().filter(|i| i.action == Action::Conflict) {
        println!("  飛ばす: {}", i.dest.join("/"));
    }
    if args.iter().any(|a| a == "--list") {
        for i in &plan.items {
            let t = &lib.tracks[i.track];
            println!(
                "  {:?}{}  {}  ← {}",
                i.action,
                if t.tags_repaired {
                    "（タグを直す）"
                } else {
                    ""
                },
                i.dest.join("/"),
                t.rel_path.display()
            );
        }
    }
    let replacing: usize = plan.items.iter().map(|i| i.replaces.len()).sum();
    if replacing > 0 {
        println!(
            "形式や並べ方が変わったので、MTO が前に入れた {replacing} 個のファイルを新しいものに置き換えます"
        );
    }
    if !plan.orphans.is_empty() {
        println!(
            "ライブラリに無くなった曲（消していません）: {} 曲",
            plan.orphans.len()
        );
    }
    let bytes = plan.bytes_to_send(&lib);
    println!(
        "送る量: {}（見積もり）  うち変換する曲: {}",
        mb(bytes),
        plan.to_encode()
    );
    for i in plan
        .items
        .iter()
        .filter(|i| matches!(i.action, Action::Copy | Action::Update))
    {
        if let format::Decision::Encode(e) = &i.decision {
            println!(
                "  変換: {} → {}",
                lib.tracks[i.track].rel_path.display(),
                e.tag()
            );
        }
    }
    // 変換する曲があるときだけ FFmpeg を探す。
    let cache = if plan.to_encode() > 0 {
        let ff = match Ffmpeg::find(flag_value(args, "--ffmpeg").map(Path::new)) {
            Ok(f) => f,
            Err(e) if dry_run => {
                println!("注意: {e}");
                println!("--dry-run なので、ここで止めます。");
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        println!("FFmpeg: {}  {}", ff.path.display(), ff.version);
        if ff.is_gpl {
            println!(
                "  注意: この FFmpeg は GPL 版です。MTO と一緒に配るときは LGPL 版を使ってください。"
            );
        }
        Some(TranscodeCache::new(TranscodeCache::default_dir(), ff)?)
    } else {
        None
    };
    if let Some(free) = storage.free_bytes()
        && bytes > free
    {
        return Err(format!("空きが足りません（必要 {} / 空き {}）", gb(bytes), gb(free)).into());
    }
    if dry_run {
        println!("--dry-run なので、ここで止めます。");
        return Ok(());
    }

    // AOA: スマホに「{n}秒後に同期」を出して待つ。「今回は同期しない」が選ばれたら、
    // 「今すぐ同期」が押されるかケーブルが抜かれるまで待つ。
    let pc_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
    let mut told = None;
    storage.begin_sync(&pc_name, false, &mut |w| {
        let first = match w {
            SyncWait::Waiting { .. } => "スマホで同期を待っています。",
            SyncWait::Skipped => {
                "スマホで「今回は同期しない」が選ばれました。「今すぐ同期」を待っています。"
            }
        };
        if told != Some(first) {
            println!("{first}");
            told = Some(first);
        }
        WaitReply::Keep
    })?;
    // スマホで「中止」が押されたら止める。
    let stopped = std::cell::Cell::new(false);
    let mut reporter = sync::Reporter::new(&lib, &plan);
    let t = Instant::now();
    let mut save = |m: &Manifest| -> std::io::Result<()> {
        if !wireless {
            m.save(storage.as_ref())?;
        }
        if let Some((path, p)) = &mut pc {
            if wireless {
                p.current = m.clone();
            } else {
                *p = PcManifest::wired(m);
            }
            p.save(path)?;
        }
        Ok(())
    };
    let out = sync::execute_with(
        &lib,
        storage.as_ref(),
        &mut manifest,
        &plan,
        cache.as_ref(),
        &|| stopped.get(),
        &mut save,
        |p| {
            if let Some(r) = reporter.on(&p)
                && storage.report_sync(&r)
            {
                println!("スマホで中止が押されました。");
                stopped.set(true);
            }
            match p {
                Progress::Start {
                    index,
                    total,
                    dest,
                    bytes,
                    ..
                } => {
                    println!(
                        "[{}/{}] {}  {}",
                        index + 1,
                        total,
                        dest.join("/"),
                        mb(bytes)
                    );
                }
                Progress::Encoding { tag, .. } => println!("    変換中: {tag}"),
                Progress::Failed { error, .. } => println!("    失敗: {error}"),
                Progress::Done { .. } | Progress::Bytes { .. } => {}
            }
        },
    )?;
    let mut out = out;
    // AOA: ほかの経路で入れた曲は、置き換えや削除にスマホでの確認が要る。まとめて 1 回確かめ、
    // 許可されたら（消えたので）もう一度計画して送る。
    let consent = if out.failed.is_empty() {
        None
    } else {
        match storage.ask_pending_consent() {
            Ok(c) => c,
            Err(e) => {
                println!("スマホでの確認を頼めませんでした: {e}");
                None
            }
        }
    };
    if let Some((asked, granted)) = consent
        && asked > 0
    {
        println!(
            "スマホで、ほかの経路で入れた {asked} 個のファイルの削除を確かめてもらいました: {}",
            if granted {
                "許可"
            } else {
                "拒否（そのまま残します）"
            }
        );
        if granted {
            let plan = sync::plan(
                &lib,
                storage.as_ref(),
                &manifest,
                &music_dir,
                &LayoutOptions::default(),
                |t| format::decide_full(t, preset, &cap, info, upsample),
            )?;
            let again = sync::execute_with(
                &lib,
                storage.as_ref(),
                &mut manifest,
                &plan,
                cache.as_ref(),
                &|| false,
                &mut save,
                |p| {
                    if let Progress::Start {
                        index, total, dest, ..
                    } = p
                    {
                        println!("[{}/{}] {}", index + 1, total, dest.join("/"));
                    } else if let Progress::Failed { error, .. } = p {
                        println!("    失敗: {error}");
                    }
                },
            )?;
            out.copied += again.copied;
            out.adopted += again.adopted;
            out.encoded += again.encoded;
            out.replaced += again.replaced;
            out.bytes += again.bytes;
            out.failed = again.failed;
        }
    }
    storage.report_sync(&reporter.finish(&out));
    let secs = t.elapsed().as_secs_f64();
    println!(
        "完了: 送った {} 曲（うち今回変換 {} 曲、置き換えて消した古いファイル {}、{}、{:.1} 秒、{:.1} MB/s） / 記録だけ足した {} 曲 / 失敗 {} 曲",
        out.copied,
        out.encoded,
        out.replaced,
        mb(out.bytes),
        secs,
        out.bytes as f64 / 1_048_576.0 / secs.max(0.001),
        out.adopted,
        out.failed.len()
    );
    if !out.failed.is_empty() {
        return Err("送れなかった曲があります".into());
    }
    Ok(())
}

#[cfg(windows)]
fn cleanup(args: &[String]) -> Res<()> {
    let target = args.first().ok_or("送り先を指定してください")?;
    let music = split_path(args.get(1).ok_or("消す音楽フォルダを指定してください")?);
    if music.is_empty() {
        return Err("いちばん上は消せません".into());
    }
    let storage = open_target(target)?;
    let mut paths = vec![music.clone()];
    // モバイル連携からは .mto が見えないし、消せない（ごみ箱へ移すだけ）。
    if !target.starts_with("phonelink:") {
        paths.push(vec![marker::MARKER_DIR.to_string()]);
    }
    for p in paths {
        if storage.exists(&p)? {
            storage.remove(&p)?;
            println!("削除: {}", p.join("/"));
        } else {
            println!("ありません: {}", p.join("/"));
        }
    }
    Ok(())
}

/// `mto cd drives | info [ドライブ] [--cddb <URL>] [--no-lookup] | rip <ライブラリ> [--drive A:] [--release 番号] [--tracks 1,3] [--cddb <URL>] [--no-lookup]`
#[cfg(windows)]
fn cd_cmd(args: &[String]) -> Res<()> {
    use mto_core::rip::{self, RipMeta};
    use mto_core::{cddb, musicbrainz};
    use mto_device::cdrom::{self, CdReader};

    let pick_drive = |given: Option<&str>| -> Res<String> {
        if let Some(d) = given {
            return Ok(d.to_string());
        }
        cdrom::list_drives()
            .into_iter()
            .next()
            .map(|d| d.drive)
            .ok_or_else(|| "CD ドライブが見つかりません".into())
    };
    let no_lookup = args.iter().any(|a| a == "--no-lookup");
    let cddb_url: Option<String> = match flag_value(args, "--cddb") {
        Some(u) => cddb::normalize_url(u)?,
        None => Settings::load_from(&Settings::default_path())
            .ok()
            .and_then(|s| s.cd.cddb_url)
            .and_then(|u| cddb::normalize_url(&u).ok().flatten()),
    };
    let lookup = |toc: &mto_core::discid::Toc| -> Vec<musicbrainz::CdRelease> {
        if no_lookup {
            return Vec::new();
        }
        let mut out = match musicbrainz::lookup(toc) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("{e}");
                Vec::new()
            }
        };
        if !out.iter().any(|r| r.exact)
            && let Some(url) = cddb_url.as_deref()
        {
            match cddb::lookup(toc, url) {
                Ok(extra) => {
                    out.extend(extra);
                    out.sort_by_key(|r| !r.exact);
                }
                Err(e) => eprintln!("{e}"),
            }
        }
        out
    };
    let mmss = |secs: f64| format!("{}:{:02}", secs as u32 / 60, secs as u32 % 60);

    match args.first().map(String::as_str) {
        Some("drives") => {
            for d in cdrom::list_drives() {
                println!("{}  {}", d.drive, d.name);
            }
            Ok(())
        }
        Some("info") => {
            let drive = pick_drive(args.get(1).map(String::as_str).filter(|a| !a.starts_with("--")))?;
            let toc = CdReader::open(&drive)?.read_toc()?;
            println!(
                "{drive}  {} 曲  {}  Disc ID {}",
                toc.track_count(),
                mmss(toc.total_seconds()),
                toc.musicbrainz_id()
            );
            let found = lookup(&toc);
            if found.is_empty() && !no_lookup {
                if cddb_url.is_some() {
                    println!("MusicBrainz と CDDB サーバーに見つかりませんでした");
                } else {
                    println!("MusicBrainz に見つかりませんでした");
                }
            }
            for (i, r) in found.iter().enumerate() {
                println!(
                    "\n[{}] {} / {}  {}{}{}{}",
                    i + 1,
                    r.artist,
                    r.title,
                    r.date.as_deref().unwrap_or("日付なし"),
                    r.country.as_deref().map(|c| format!("  {c}")).unwrap_or_default(),
                    if r.disc_total > 1 { format!("  {}/{} 枚目", r.disc_number, r.disc_total) } else { String::new() },
                    if cddb::is_cddb_id(&r.release_id) { "  （CDDB）" } else { "" },
                );
                if !r.exact {
                    println!("    （Disc ID は未登録。長さの近い盤）");
                }
                for t in &r.tracks {
                    let len = toc.track_seconds(t.number as u8).map(mmss).unwrap_or_default();
                    println!("    {:02} {}  {}  {}", t.number, len, t.title, if t.artist != r.artist { &t.artist } else { "" });
                }
            }
            Ok(())
        }
        Some("rip") => {
            let library = Path::new(args.get(1).ok_or("取り込み先のライブラリを指定してください")?);
            let drive = pick_drive(flag_value(args, "--drive"))?;
            let mut reader = CdReader::open(&drive)?;
            let toc = reader.read_toc()?;
            let disc_id = toc.musicbrainz_id();
            let found = lookup(&toc);
            let release = match flag_value(args, "--release") {
                Some(n) => {
                    let i: usize = n.parse().map_err(|_| "--release は番号で")?;
                    Some(found.get(i.wrapping_sub(1)).ok_or("その番号の候補はありません")?)
                }
                None => found.first(),
            };
            let cover = release.and_then(|r| musicbrainz::front_cover(&r.release_id));
            match release {
                Some(r) => println!(
                    "{} / {}{}",
                    r.artist,
                    r.title,
                    if cover.is_some() { "（ジャケットあり）" } else { "" }
                ),
                None => println!("曲名が分からないまま取り込みます（Disc ID {disc_id}）"),
            }
            let numbers: Vec<u8> = match flag_value(args, "--tracks") {
                Some(list) => list
                    .split(',')
                    .map(|s| s.trim().parse::<u8>().map_err(|_| format!("曲番号が読めません: {s}")))
                    .collect::<Result<_, _>>()?,
                None => (toc.first_track..=toc.last_track).collect(),
            };
            let started = Instant::now();
            for n in numbers {
                let meta = match release {
                    Some(r) => RipMeta::from_release(r, n as u32),
                    None => RipMeta::unknown(&disc_id, n as u32, toc.track_count() as u32),
                };
                let target = meta.library_path(library);
                if target.exists() {
                    println!("{n:02} もうあります: {}", target.display());
                    continue;
                }
                let t0 = Instant::now();
                let mut last = 0;
                let path = rip::rip_track(&mut reader, &toc, n, &target, &|| false, &mut |done, total| {
                    let pct = done * 100 / total.max(1);
                    if pct / 10 != last {
                        last = pct / 10;
                        eprint!("\r{n:02} {pct:3}%");
                    }
                })?;
                rip::write_tags(&path, &meta, cover.as_deref())?;
                let secs = toc.track_seconds(n).unwrap_or(0.0);
                eprint!("\r");
                println!(
                    "{n:02} {}  {}  {:.1}倍速",
                    meta.title,
                    mb(std::fs::metadata(&path)?.len()),
                    secs / t0.elapsed().as_secs_f64().max(0.001)
                );
            }
            println!("おわり（{:.0} 秒）", started.elapsed().as_secs_f64());
            Ok(())
        }
        _ => Err("使い方: mto cd drives | info [ドライブ] | rip <ライブラリ> [--drive A:] [--release 番号] [--tracks 1,3] [--no-lookup]".into()),
    }
}

#[cfg(not(windows))]
fn cd_cmd(_: &[String]) -> Res<()> {
    Err("今のところ Windows 専用です".into())
}

#[cfg(not(windows))]
fn devices() -> Res<()> {
    Err("今のところ Windows 専用です".into())
}
#[cfg(not(windows))]
fn link_cmd(_: &[String]) -> Res<()> {
    Err("今のところ Windows 専用です".into())
}
#[cfg(not(windows))]
fn sync_cmd(_: &[String]) -> Res<()> {
    Err("今のところ Windows 専用です".into())
}
#[cfg(not(windows))]
fn cleanup(_: &[String]) -> Res<()> {
    Err("今のところ Windows 専用です".into())
}

/// 試験用: AOA のスマホのフォルダを、下の階層まで一覧する（アプリが作ったファイルか、も出す）。
/// `mto dev-aoa-ls <シリアル番号> <フォルダ>`
#[cfg(windows)]
fn dev_aoa_ls(args: &[String]) -> Res<()> {
    let serial = args.first().ok_or("シリアル番号を指定してください")?;
    let dir = split_path(args.get(1).map(String::as_str).unwrap_or("Music"));
    let s = mto_device::aoa::connect_paired(serial)?;
    fn walk(s: &mto_device::aoa::AoaStorage, dir: Vec<String>) -> Res<()> {
        let a = s.list_raw(&dir)?;
        for e in a["entries"].as_array().into_iter().flatten() {
            let mut p = dir.clone();
            p.push(e["name"].as_str().unwrap_or_default().to_owned());
            if e["dir"].as_bool() == Some(true) {
                walk(s, p)?;
            } else {
                let joined = p.join("/");
                // MTO_LS_CODEPOINTS=1 なら、ASCII 以外の文字のコードポイントも出す（正規化の違いを見るため）。
                if std::env::var_os("MTO_LS_CODEPOINTS").is_some() {
                    let cps: Vec<String> = joined
                        .chars()
                        .filter(|c| !c.is_ascii())
                        .map(|c| format!("{:04X}", c as u32))
                        .collect();
                    println!("    {}", cps.join(" "));
                }
                println!(
                    "{}  {} バイト  {}",
                    joined,
                    e["size"],
                    if e["own"].as_bool() == Some(true) {
                        "アプリが作った"
                    } else {
                        "ほかの経路"
                    }
                );
            }
        }
        Ok(())
    }
    walk(&s, dir)
}

/// 試験用: AOA のスマホのファイルを 1 つ消す。`mto dev-aoa-rm <シリアル番号> <パス>`
#[cfg(windows)]
fn dev_aoa_rm(args: &[String]) -> Res<()> {
    let serial = args.first().ok_or("シリアル番号を指定してください")?;
    let path = split_path(args.get(1).ok_or("パスを指定してください")?);
    let s = mto_device::aoa::connect_paired(serial)?;
    s.remove(&path)?;
    println!("削除: {}", path.join("/"));
    Ok(())
}

/// 試験用: 1曲を読み、タグを書き直したコピーを `<出力先フォルダ>` に作る。
/// `mto dev-retag <曲> <出力先フォルダ> [utf-8|source|shift-jis|none]`
fn dev_retag(args: &[String]) -> Res<()> {
    let src = Path::new(args.first().ok_or("曲を指定してください")?);
    let out_dir = Path::new(args.get(1).ok_or("出力先フォルダを指定してください")?);
    let info = match args.get(2) {
        None => format::InfoEncoding::default(),
        Some(s) => format::InfoEncoding::parse(s)
            .ok_or("utf-8 / source / shift-jis / none のどれかです")?,
    };
    let lib = library::scan(src.parent().ok_or("曲のフォルダがありません")?);
    let track = lib
        .tracks
        .iter()
        .find(|t| t.path == src)
        .ok_or("その曲を読めませんでした")?;
    println!(
        "読んだタグ: {:?} / {:?} / {:?}  直したか: {}  元の INFO: {:?}",
        track.tags.title,
        track.tags.album,
        track.extra.genre,
        track.tags_repaired,
        track.extra.info_encoding
    );
    let tmp = mto_core::retag::retagged_copy(track, out_dir, info)?;
    let dest = out_dir.join(format!(
        "{}-{}.wav",
        src.file_stem().unwrap_or_default().to_string_lossy(),
        info.slug()
    ));
    std::fs::rename(&tmp, &dest)?;
    println!("作成: {}", dest.display());
    Ok(())
}

/// 試験用のライブラリを作る。2枚組のアルバム、普通のアルバム、タグのない曲、使えない文字を含む曲。
fn make_library(dir: &str) -> Res<()> {
    use lofty::config::WriteOptions;
    use lofty::tag::{Accessor, ItemKey, Tag, TagExt, TagType};

    /// (アーティスト, アルバム, 曲名, 曲番号, ディスク番号)
    type Tags<'a> = (&'a str, &'a str, &'a str, u32, u32);

    let root = Path::new(dir);
    let songs: &[(&str, Option<Tags>)] = &[
        (
            "Artist A/Album One/a1.wav",
            Some(("テスト アーティスト", "最初のアルバム", "はじまり", 1, 1)),
        ),
        (
            "Artist A/Album One/a2.wav",
            Some((
                "テスト アーティスト",
                "最初のアルバム",
                "What? Why: \"Yes\"",
                2,
                1,
            )),
        ),
        (
            "Box/disc1.wav",
            Some(("Box Artist", "Two Disc Set", "Disc One Song", 1, 1)),
        ),
        (
            "Box/disc2.wav",
            Some(("Box Artist", "Two Disc Set", "Disc Two Song", 1, 2)),
        ),
        ("loose/no tags here.wav", None),
    ];
    for (rel, tags) in songs {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, silent_wav(2))?;
        if let Some((artist, album, title, track, disc)) = tags {
            let mut tag = Tag::new(TagType::Id3v2);
            tag.insert_text(ItemKey::AlbumArtist, artist.to_string());
            tag.set_artist(artist.to_string());
            tag.set_album(album.to_string());
            tag.set_title(title.to_string());
            tag.set_track(*track);
            tag.set_disk(*disc);
            tag.save_to_path(&path, WriteOptions::default())?;
        }
        println!("作成: {}", path.display());
    }
    Ok(())
}

/// `secs` 秒の無音の WAV（44.1kHz / 16bit / ステレオ）。
fn silent_wav(secs: u32) -> Vec<u8> {
    let rate = 44_100u32;
    let data_len = rate * 4 * secs;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    b.resize(b.len() + data_len as usize, 0);
    b
}
