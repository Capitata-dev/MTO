//! - mto-setup に、アイコンとマニフェスト（管理者として動く）を付ける。
//!   `MTO_SETUP_AS_INVOKER=1` のときは管理者にならない（MTO_SETUP_TEST_ROOT で試すとき）。
//! - 画面（`../mto-app/ui/dist-setup`、`npm run build` で作る）を中に入れる。
//!   ないときは、その旨の 1 枚だけを入れる。`MTO_SETUP_REQUIRE_UI=1` なら止める（リリース）。
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-env-changed=MTO_SETUP_AS_INVOKER");
    println!("cargo:rerun-if-env-changed=MTO_SETUP_REQUIRE_UI");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let invoker = std::env::var("MTO_SETUP_AS_INVOKER").is_ok_and(|v| v == "1");
        let manifest = manifest_dir.join(if invoker {
            "setup-test.manifest"
        } else {
            "setup.manifest"
        });
        let icon = manifest_dir.join("../mto-app/icons/icon.ico");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rerun-if-changed={}", icon.display());
        let rc = out.join("setup.rc");
        std::fs::write(
            &rc,
            format!(
                "1 ICON \"{}\"\n1 24 \"{}\"\n",
                slash(&icon),
                slash(&manifest)
            ),
        )
        .unwrap();
        embed_resource::compile_for(&rc, ["mto-setup"], embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }

    let ui = manifest_dir.join("../mto-app/ui/dist-setup");
    println!("cargo:rerun-if-changed={}", ui.display());
    let mut files = Vec::new();
    if ui.join("setup.html").is_file() {
        collect(&ui, &ui, &mut files);
    } else if std::env::var("MTO_SETUP_REQUIRE_UI").is_ok_and(|v| v == "1") {
        panic!(
            "{} がありません。apps/mto-app/ui で npm run build を先に。",
            ui.display()
        );
    }
    let mut src = String::from("pub static UI: &[(&str, &[u8])] = &[\n");
    for (name, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        writeln!(
            src,
            "    ({name:?}, include_bytes!({:?})),",
            path.display().to_string()
        )
        .unwrap();
    }
    src.push_str("];\n");
    std::fs::write(out.join("ui.rs"), src).unwrap();
}

fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(root, &path, files);
        } else if path.extension().is_some_and(|e| e == "woff") {
            // WebView2 は woff2 を読むので、古い形の woff は要らない。
        } else {
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            files.push((name, path));
        }
    }
}

fn slash(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}
