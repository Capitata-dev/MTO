//! 試作用: この PC から見える機器を一覧する。
//!
//! `cargo run -p mto-device --bin mto-probe`                       … 機器の一覧
//! `cargo run -p mto-device --bin mto-probe -- push-test "Pixel 7a"`  … MTP の書き込み試験
//! `cargo run -p mto-device --bin mto-probe -- drive-test F:`          … ドライブの書き込み試験

fn main() {
    #[cfg(windows)]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.first().map(String::as_str) == Some("drive-test") {
            let root = args.get(1).map(String::as_str).unwrap_or("");
            if let Err(e) = drive_test(root) {
                println!("失敗: {e}");
                std::process::exit(1);
            }
            return;
        }
        if args.first().map(String::as_str) == Some("cleanup-test") {
            let name = args.get(1).map(String::as_str).unwrap_or("");
            if let Err(e) = cleanup_test(name) {
                println!("失敗: {e}");
                std::process::exit(1);
            }
            return;
        }
        if args.first().map(String::as_str) == Some("push-test") {
            let name = args.get(1).map(String::as_str).unwrap_or("");
            if let Err(e) = push_test(name) {
                println!("失敗: {e}");
                std::process::exit(1);
            }
            return;
        }

        use mto_device::{msc, mtp};

        println!("== ドライブ（USB ストレージ / SD カード / 内蔵）==");
        for v in msc::list_volumes() {
            println!(
                "{}  {:?}  label=\"{}\"  serial={:08X}  fs={}  {:.1} GB 中 {:.1} GB 空き",
                v.root,
                v.kind,
                v.label,
                v.serial,
                v.file_system,
                v.total_bytes as f64 / 1e9,
                v.free_bytes as f64 / 1e9,
            );
        }

        println!();
        println!("== ポータブルデバイス（WPD / MTP）==");
        match mtp::list_devices() {
            Ok(list) if list.is_empty() => println!("（なし）"),
            Ok(list) => {
                for d in list {
                    println!(
                        "{}  [{}]  {}",
                        d.friendly_name, d.manufacturer, d.description
                    );
                    println!("    {}", d.pnp_id);
                    if d.pnp_id.to_ascii_lowercase().contains("usbstor") {
                        println!("    （USB ストレージの機器。ドライブ側で扱うので中は見ない）");
                        continue;
                    }
                    match mtp::Device::open(&d.pnp_id).and_then(|dev| dev.storages()) {
                        Ok(st) if st.is_empty() => println!(
                            "    保存領域が見えません。スマホの画面ロックを解除し、USB を「ファイル転送」にしてください。"
                        ),
                        Ok(st) => {
                            for s in st {
                                println!(
                                    "    - {}  {:.1} GB 中 {:.1} GB 空き  (id={})",
                                    s.name,
                                    s.total_bytes as f64 / 1e9,
                                    s.free_bytes as f64 / 1e9,
                                    s.object_id
                                );
                            }
                        }
                        Err(e) => println!("    開けませんでした: {e}"),
                    }
                }
            }
            Err(e) => println!("取得に失敗: {e}"),
        }
    }
    #[cfg(not(windows))]
    println!("今のところ Windows 専用です。");
}

/// MTP の書き込み試験。Music/MTO-test/ にファイルを1つ書き、読み戻して比べ、最後にフォルダごと消す。
#[cfg(windows)]
fn push_test(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    use mto_device::mtp;
    use std::time::Instant;

    let info = mtp::list_devices()?
        .into_iter()
        .find(|d| !name.is_empty() && d.friendly_name.contains(name))
        .ok_or_else(|| format!("「{name}」という名前の機器が見つかりません"))?;
    println!("機器: {} ({})", info.friendly_name, info.manufacturer);
    let dev = mtp::Device::open(&info.pnp_id)?;
    let storage = dev
        .storages()?
        .into_iter()
        .next()
        .ok_or("保存領域が見えません（画面ロック解除と「ファイル転送」を確認）")?;
    println!("保存領域: {}", storage.name);

    let music = dev
        .find_child(&storage.object_id, "Music")?
        .ok_or("Music フォルダがありません")?;
    if dev.find_child(&music, "MTO-test")?.is_some() {
        return Err("Music/MTO-test がすでにあります。中身を消さないよう、ここで止めます".into());
    }
    let folder = dev.ensure_folder(&music, "MTO-test")?;
    println!("作成: Music/MTO-test");

    // 8 MB の試験データ（再現できる疑似乱数）。
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let data: Vec<u8> = (0..8 * 1024 * 1024)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect();

    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let t = Instant::now();
        let file = dev.write_file(&folder, "mto-test.bin", &data)?;
        let w = t.elapsed().as_secs_f64();
        println!(
            "書き込み: {} MB を {:.2} 秒（{:.1} MB/s）",
            data.len() / 1_048_576,
            w,
            data.len() as f64 / 1_048_576.0 / w
        );

        let t = Instant::now();
        let back = dev.read_file(&file)?;
        let r = t.elapsed().as_secs_f64();
        println!(
            "読み戻し: {} MB を {:.2} 秒（{:.1} MB/s）",
            back.len() / 1_048_576,
            r,
            back.len() as f64 / 1_048_576.0 / r
        );

        if back == data {
            println!("中身: 一致");
            Ok(())
        } else {
            Err(format!(
                "中身が一致しません（書いた {} バイト / 読んだ {} バイト）",
                data.len(),
                back.len()
            )
            .into())
        }
    })();

    dev.delete(&folder)?;
    let gone = dev.find_child(&music, "MTO-test")?.is_none();
    println!(
        "後片付け: Music/MTO-test を削除 → {}",
        if gone {
            "消えました"
        } else {
            "まだ残っています"
        }
    );
    result
}

/// push-test が残した Music/MTO-test だけを消す。
#[cfg(windows)]
fn cleanup_test(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    use mto_device::mtp;
    let info = mtp::list_devices()?
        .into_iter()
        .find(|d| !name.is_empty() && d.friendly_name.contains(name))
        .ok_or_else(|| format!("「{name}」という名前の機器が見つかりません"))?;
    let dev = mtp::Device::open(&info.pnp_id)?;
    let storage = dev
        .storages()?
        .into_iter()
        .next()
        .ok_or("保存領域が見えません")?;
    let music = dev
        .find_child(&storage.object_id, "Music")?
        .ok_or("Music フォルダがありません")?;
    match dev.find_child(&music, "MTO-test")? {
        None => println!("Music/MTO-test はありません"),
        Some(folder) => {
            for c in dev.children(&folder)? {
                println!("中身: {}", dev.file_name(&c)?);
            }
            println!("削除します…");
            dev.delete(&folder)?;
            println!(
                "削除: {}",
                if dev.find_child(&music, "MTO-test")?.is_none() {
                    "消えました"
                } else {
                    "まだ残っています"
                }
            );
        }
    }
    Ok(())
}

/// ドライブ（USB ストレージ）の書き込み試験。<ドライブ>\MTO-test\ にファイルを1つ書き、
/// 読み戻して比べ、最後にフォルダごと消す。内蔵ドライブ（Fixed）には書かない。
#[cfg(windows)]
fn drive_test(root: &str) -> Result<(), Box<dyn std::error::Error>> {
    use mto_device::msc;
    use std::io::Write;
    use std::time::Instant;

    let letter = root.trim_end_matches(['\\', ':']).to_ascii_uppercase();
    let vol = msc::list_volumes()
        .into_iter()
        .find(|v| v.root.trim_end_matches(['\\', ':']) == letter)
        .ok_or_else(|| format!("{root} が見つかりません"))?;
    if vol.kind != msc::DriveKind::Removable {
        return Err(format!(
            "{} は {:?} です。取り外し可能なドライブにのみ書き込みます",
            vol.root, vol.kind
        )
        .into());
    }
    println!(
        "ドライブ: {}  {}  {:.1} GB",
        vol.root,
        vol.file_system,
        vol.total_bytes as f64 / 1e9
    );

    let folder = std::path::Path::new(&vol.root).join("MTO-test");
    if folder.exists() {
        return Err(format!(
            "{} がすでにあります。中身を消さないよう、ここで止めます",
            folder.display()
        )
        .into());
    }
    std::fs::create_dir(&folder)?;
    println!("作成: {}", folder.display());

    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let data: Vec<u8> = (0..8 * 1024 * 1024)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect();
    let file = folder.join("mto-test.bin");

    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let t = Instant::now();
        let mut f = std::fs::File::create(&file)?;
        f.write_all(&data)?;
        f.sync_all()?; // 機器まで書き切るのを待つ
        drop(f);
        let w = t.elapsed().as_secs_f64();
        println!(
            "書き込み: {} MB を {:.2} 秒（{:.1} MB/s）",
            data.len() / 1_048_576,
            w,
            data.len() as f64 / 1_048_576.0 / w
        );

        // 読み戻しは Windows のキャッシュから返ることがあるので、速さは参考値。
        let t = Instant::now();
        let back = std::fs::read(&file)?;
        let r = t.elapsed().as_secs_f64();
        println!(
            "読み戻し: {} MB を {:.2} 秒（参考値）",
            back.len() / 1_048_576,
            r
        );
        if back == data {
            println!("中身: 一致");
            Ok(())
        } else {
            Err("中身が一致しません".into())
        }
    })();

    std::fs::remove_dir_all(&folder)?;
    println!(
        "後片付け: {} を削除 → {}",
        folder.display(),
        if folder.exists() {
            "まだ残っています"
        } else {
            "消えました"
        }
    );
    result
}
