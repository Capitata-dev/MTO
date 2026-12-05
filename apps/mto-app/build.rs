use std::path::{Path, PathBuf};

fn main() {
    copy_ffmpeg();
    tauri_build::build()
}

/// FFmpeg fetched by `scripts\fetch-ffmpeg.ps1` (into `ffmpeg\` at the top of
/// the repository) is copied next to the program, to `target\<profile>\ffmpeg\`,
/// where Music Take-Out looks for it first. Without it, the build goes on and
/// FFmpeg is looked for elsewhere.
fn copy_ffmpeg() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest.join("../../ffmpeg");
    println!(
        "cargo:rerun-if-changed={}",
        src.join("ffmpeg.exe").display()
    );
    if !src.join("ffmpeg.exe").is_file() {
        return;
    }
    // OUT_DIR is target\<profile>\build\...\out; how deep depends on the Cargo
    // version, so look for the `build` folder.
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let Some(profile) = out
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "build"))
        .and_then(Path::parent)
    else {
        return;
    };
    let dest = profile.join("ffmpeg");
    std::fs::create_dir_all(&dest).unwrap();
    for name in ["ffmpeg.exe", "LICENSE.txt", "SOURCE.txt"] {
        let (from, to) = (src.join(name), dest.join(name));
        if from.is_file() && !same(&from, &to) {
            std::fs::copy(&from, &to).unwrap();
        }
    }
}

/// Same size and not older: already copied.
fn same(a: &Path, b: &Path) -> bool {
    match (a.metadata(), b.metadata()) {
        (Ok(a), Ok(b)) => {
            a.len() == b.len() && matches!((a.modified(), b.modified()), (Ok(x), Ok(y)) if y >= x)
        }
        _ => false,
    }
}
