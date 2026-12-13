//! mto-setup の後ろにアプリ一式をつなげて、配るセットアップを作る。
//!
//! ```text
//! mto-setup-pack --stub target/release/mto-setup.exe --out setup.exe --version 0.1.1 [--quality 11] <元>=<入れる先> ...
//! ```
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut stub, mut out, mut version, mut quality) = (None, None, None, 11u32);
    let mut files = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--stub" => stub = args.next().map(PathBuf::from),
            "--out" => out = args.next().map(PathBuf::from),
            "--version" => version = args.next(),
            "--quality" => {
                quality = args
                    .next()
                    .and_then(|q| q.parse().ok())
                    .expect("--quality <0-11>")
            }
            _ => {
                let (src, dest) = a.split_once('=').expect("<元>=<入れる先>");
                files.push((PathBuf::from(src), dest.replace('\\', "/")));
            }
        }
    }
    let (Some(stub), Some(out), Some(version)) = (stub, out, version) else {
        eprintln!(
            "usage: mto-setup-pack --stub <exe> --out <exe> --version <x.y.z> [--quality 0-11] <src>=<dest> ..."
        );
        std::process::exit(2);
    };
    let t = std::time::Instant::now();
    if let Err(e) = mto_setup::payload::pack(&stub, &out, &version, &files, quality) {
        eprintln!("{e}");
        std::process::exit(1);
    }
    let len = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    println!(
        "{} ({} bytes, {:.1} s)",
        out.display(),
        len,
        t.elapsed().as_secs_f64()
    );
}
