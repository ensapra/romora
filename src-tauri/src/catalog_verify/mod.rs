//! Proves catalog entries work, using the app's own code: for every build this computer can
//! check, it finds the release file the way the app does, downloads it (checking GitHub's
//! SHA-256), unpacks it, picks the program the launcher would start, checks the program is
//! for the right system and processor, and starts it for a few seconds. Android builds have
//! their APK's app id and activity checked against the catalog.
//!
//! CI runs it on Linux, Windows and macOS: on pull requests for the entries they change,
//! and every day for all of them (`.github/workflows/verify-catalog.yml`). Locally:
//!
//! ```sh
//! CATALOG_VERIFY="catalog/emulators/mgba.toml" cargo test --lib verify_catalog_entries -- --ignored --nocapture
//! ```
//!
//! `CATALOG_VERIFY` is `all` or file paths (relative to the repository), separated by
//! spaces or new lines. `CATALOG_VERIFY_REPORT` names a Markdown file to write the report to.
//! See "How entries are verified" in docs/catalog-format.md.

mod android;
mod binary;
mod report;
mod smoke;

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::catalog::{self, Build, Kind, Manifest};
use crate::downloads::Digest;
use report::{Report, Status};

/// How long a program gets to start before it counts as running.
const LAUNCH_WAIT: Duration = Duration::from_secs(10);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

/// Catalog files under `dir`, subfolders included.
fn catalog_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.is_dir() {
            out.extend(catalog_files(&path));
        } else if path.extension().is_some_and(|x| x == "toml") {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// The files `CATALOG_VERIFY` names: `all`, or paths. Paths outside catalog/ and deleted
/// files are skipped.
fn selected(selection: &str) -> Vec<PathBuf> {
    let root = repo_root();
    if selection.trim() == "all" {
        return catalog_files(&root.join("catalog"));
    }
    selection
        .split_whitespace()
        .filter(|p| p.starts_with("catalog/") && p.ends_with(".toml"))
        .map(|p| root.join(p))
        .filter(|p| p.is_file())
        .collect()
}

/// The platforms this computer verifies: those of its own system family, so each runs once
/// across the Linux, Windows and macOS jobs. Linux also takes Android (aapt2 runs there).
fn verified_here(platform: &str) -> bool {
    if cfg!(target_os = "windows") {
        platform.starts_with("windows")
    } else if cfg!(target_os = "macos") {
        platform.starts_with("macos")
    } else {
        platform.starts_with("linux") || platform == "android"
    }
}

/// Whether this computer can start a build's program: the platform ids it answers to.
fn runs_here(platform: &str) -> bool {
    catalog::platform_ids(catalog::current_platform()).any(|p| p == platform)
}

fn host_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    }
}

#[test]
#[ignore = "downloads releases; CI runs it with CATALOG_VERIFY set"]
fn verify_catalog_entries() {
    let selection = std::env::var("CATALOG_VERIFY").unwrap_or_default();
    let files = selected(&selection);
    let scratch = std::env::temp_dir().join(format!("romora-verify-{}", std::process::id()));
    let mut report = Report::default();
    let aapt2 = android::aapt2();
    tauri::async_runtime::block_on(async {
        for file in &files {
            verify_file(file, &scratch, aapt2.as_deref(), &mut report).await;
        }
    });
    let _ = std::fs::remove_dir_all(&scratch);
    let markdown = report.markdown(host_name());
    if let Ok(path) = std::env::var("CATALOG_VERIFY_REPORT") {
        std::fs::write(&path, &markdown).expect("write the report");
    }
    let failures = report.count(Status::Fail);
    assert!(failures == 0, "{failures} catalog checks failed:\n\n{markdown}");
    if report.is_empty() {
        println!("Nothing to verify on {} for: {selection}", host_name());
    }
}

async fn verify_file(file: &Path, scratch: &Path, aapt2: Option<&Path>, report: &mut Report) {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => return report.add(&name, "-", "format", Status::Fail, e.to_string()),
    };
    let m = match Manifest::parse_strict(&text) {
        Ok(m) => m,
        Err(e) => return report.add(&name, "-", "format", Status::Fail, e),
    };
    // Checks that don't depend on the system run once, on Linux.
    if cfg!(target_os = "linux") {
        report.add(&m.id, "-", "format", Status::Ok, "valid, no unknown keys");
        if let Some(url) = m.art_url() {
            check_art(&m, url, report).await;
        }
    }
    for build in m.builds.iter().filter(|b| verified_here(&b.platform)) {
        let dir = scratch.join(format!("{}-{}", m.id, build.platform));
        let _ = std::fs::remove_dir_all(&dir);
        verify_build(&m, build, &dir, aapt2, report).await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}

async fn check_art(m: &Manifest, url: reqwest::Url, report: &mut Report) {
    let art = m.art.as_deref().unwrap_or_default();
    match crate::http::client().head(url).timeout(Duration::from_secs(20)).send().await {
        Ok(r) => {
            let kind = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
            if r.status().is_success() && kind.starts_with("image/") {
                report.add(&m.id, "-", "art", Status::Ok, art);
            } else {
                report.add(&m.id, "-", "art", Status::Fail, format!("{art}: {} {kind}", r.status()));
            }
        }
        // The app copes without art, and this may be a network hiccup.
        Err(e) => report.add(&m.id, "-", "art", Status::Warn, format!("{art}: {e}")),
    }
}

async fn verify_build(m: &Manifest, b: &Build, dir: &Path, aapt2: Option<&Path>, report: &mut Report) {
    let (id, platform) = (m.id.as_str(), b.platform.as_str());
    let download = match retry(|| crate::github::resolve_build(m, b)).await {
        Ok(d) => d,
        Err(e) => return report.add(id, platform, "release", Status::Fail, e),
    };
    report.add(id, platform, "release", Status::Ok, format!("{}: {}", download.version, download.file));

    // Same fetch and checksum check as the app's downloads.
    let staging = dir.join("staging");
    let file = staging.join(&download.file);
    let digest = download.digest.as_deref().and_then(Digest::parse);
    let _ = std::fs::create_dir_all(&staging);
    if let Err(e) = retry(|| crate::downloads::download(&download.url, &file, digest.as_ref(), |_, _| {})).await {
        return report.add(id, platform, "download", Status::Fail, e);
    }
    let size = std::fs::metadata(&file).map(|f| f.len()).unwrap_or(0);
    let checked = if digest.is_some() { "SHA-256 matches GitHub's" } else { "no checksum published" };
    report.add(id, platform, "download", Status::Ok, format!("{:.1} MB, {checked}", size as f64 / 1e6));

    if platform == "android" {
        let Some(aapt2) = aapt2 else {
            return report.add(id, platform, "app id", Status::Warn, "not checked: set ANDROID_HOME to an SDK with build-tools");
        };
        for (check, status, detail) in android::check(aapt2, &file, b.android.as_ref()) {
            report.add(id, platform, check, status, detail);
        }
        return;
    }

    // Unpack and pick the program exactly as an install and the launcher do.
    let installed = match crate::downloads::unpack_download(&file, &staging) {
        Ok(p) => p,
        Err(e) => return report.add(id, platform, "unpack", Status::Fail, e.to_string()),
    };
    if installed != file {
        report.add(id, platform, "unpack", Status::Ok, "unpacked");
    }
    let program = match crate::launcher::spec::resolve_program(&installed, b, id, &m.name) {
        Ok(p) => p,
        Err(e) if m.kind == Kind::Port && has_recomplauncher_profile(&installed) => {
            return report.add(id, platform, "program", Status::Warn, format!("starts through its recomplauncher.json, not checked here ({e})"));
        }
        Err(e) => return report.add(id, platform, "program", Status::Fail, e),
    };
    let shown = program.strip_prefix(&staging).unwrap_or(&program).display().to_string();
    if looks_like_installer(&program) {
        return report.add(id, platform, "program", Status::Fail, format!("{shown} looks like an installer; Romora only runs programs, so pick a portable build"));
    }
    match binary::read(&program).map_err(|e| e.to_string()).and_then(|bin| binary::fits(platform, &bin).map(|note| (bin, note))) {
        Ok((bin, None)) => report.add(id, platform, "program", Status::Ok, format!("{shown} ({bin})")),
        Ok((bin, Some(note))) => report.add(id, platform, "program", Status::Warn, format!("{shown} ({bin}): {note}")),
        Err(e) => return report.add(id, platform, "program", Status::Fail, format!("{shown} {e}")),
    }

    if runs_here(platform) {
        crate::launcher::spec::ensure_executable(&program);
        let (status, detail) = smoke::launch(&program, LAUNCH_WAIT, dir);
        report.add(id, platform, "start", status, detail);
    }
}

/// Whether a port's download carries a recomplauncher.json (in its folder or one below),
/// which then says what to start.
/// Runs `step` up to three times, so a network hiccup doesn't fail an entry.
async fn retry<T, F: std::future::Future<Output = Result<T, String>>>(mut step: impl FnMut() -> F) -> Result<T, String> {
    let mut last = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(5 * attempt)).await;
        }
        match step().await {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn has_recomplauncher_profile(installed: &Path) -> bool {
    let root = if installed.is_file() { installed.parent().unwrap_or(installed) } else { installed };
    let here = |d: &Path| d.join("recomplauncher.json").is_file();
    here(root) || std::fs::read_dir(root).into_iter().flatten().flatten().any(|e| e.path().is_dir() && here(&e.path()))
}

/// Setup programs, which the app can't use: it runs a game's program straight from its folder
/// every time, and an installer would put the game somewhere Romora never looks.
fn looks_like_installer(program: &Path) -> bool {
    let n = program.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    n.ends_with(".msi") || ((n.contains("setup") || n.contains("installer")) && !n.contains("uninstall"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_verifies_its_own_platforms() {
        let all = ["windows-x86_64", "linux-x86_64", "linux-aarch64", "android", "macos", "macos-aarch64", "macos-x86_64"];
        let here: Vec<_> = all.iter().filter(|p| verified_here(p)).collect();
        assert!(!here.is_empty());
        // The platform this computer runs is among those it verifies.
        assert!(verified_here(catalog::current_platform()));
    }

    #[test]
    fn picks_files_from_the_selection() {
        let root = repo_root();
        assert!(selected("all").len() > 30);
        let one = selected("catalog/emulators/mgba.toml README.md catalog/emulators/gone.toml");
        assert_eq!(one, [root.join("catalog/emulators/mgba.toml")]);
    }

    #[test]
    fn setup_programs_are_installers() {
        assert!(looks_like_installer(Path::new("x/App-Setup-1.2.exe")));
        assert!(looks_like_installer(Path::new("x/app.msi")));
        assert!(!looks_like_installer(Path::new("x/mGBA.exe")));
        assert!(looks_like_installer(Path::new("x/Game_Installer-x86_64.AppImage")));
    }
}
