use std::path::Path;

fn main() {
    bundle_catalog();
    tauri_build::build()
}

/// Lists every `catalog/**/*.toml` so the app ships the whole catalog without a hand-kept list.
fn bundle_catalog() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../catalog");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    for kind in ["recomps", "emulators"] {
        let dir = root.join(kind);
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        entries.sort();
        for path in entries {
            if path.extension().is_some_and(|e| e == "toml") {
                files.push(format!("include_str!({:?})", path.to_string_lossy()));
            }
        }
    }
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("catalog_files.rs");
    std::fs::write(out, format!("&[{}]", files.join(",\n"))).expect("write catalog list");
}
