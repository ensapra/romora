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
    for kind in ["ports", "emulators"] {
        let dir = root.join(kind);
        collect_catalog(&dir, &mut files);
    }
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("catalog_files.rs");
    std::fs::write(out, format!("&[{}]", files.join(",\n"))).expect("write catalog list");
}

fn collect_catalog(dir: &Path, files: &mut Vec<String>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut entries: Vec<_> = std::fs::read_dir(dir).expect("catalog directory exists")
        .map(|e| e.expect("read catalog entry")).collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type().expect("catalog entry type");
        if kind.is_dir() {
            collect_catalog(&path, files);
        } else if kind.is_file() && path.extension().is_some_and(|e| e == "toml") {
            files.push(format!("include_str!({:?})", path.to_string_lossy()));
        }
    }
}
