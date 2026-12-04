//! macOS apps: a download holds `Name.app` bundles, and the program to start is the one the
//! bundle's `Info.plist` names under `Contents/MacOS`. Starting it directly (rather than
//! through `open`) passes the launch arguments and lets Romora wait for the game to end.
//!
//! Pure file-system lookups, so they are tested on every platform.

use std::path::{Path, PathBuf};

use super::spec;

fn is_bundle(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")) && path.join("Contents").is_dir()
}

/// Every `.app` bundle under `root` (a few levels deep, never inside another bundle),
/// relative to `root`.
pub fn list_bundles(root: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            if is_bundle(&path) {
                if let Ok(rel) = path.strip_prefix(root) {
                    out.push(rel.to_path_buf());
                }
            } else if depth < 3 {
                walk(root, &path, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    if is_bundle(root) {
        out.push(PathBuf::new());
    } else {
        walk(root, root, 0, &mut out);
    }
    out.sort();
    out
}

/// `CFBundleExecutable` from an XML property list.
fn plist_executable(xml: &str) -> Option<String> {
    let after = &xml[xml.find("<key>CFBundleExecutable</key>")? + "<key>CFBundleExecutable</key>".len()..];
    let value = after.trim_start().strip_prefix("<string>")?;
    let name = value[..value.find("</string>")?].trim();
    // A name, never a path out of the bundle.
    (!name.is_empty() && !name.contains('/') && name != "..").then(|| name.to_string())
}

/// The bundle's `Info.plist` as XML. Binary lists are converted by the system's `plutil`.
fn read_plist(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.starts_with(b"bplist") {
        #[cfg(target_os = "macos")]
        {
            let out = std::process::Command::new("/usr/bin/plutil")
                .args(["-convert", "xml1", "-o", "-"])
                .arg(path)
                .output()
                .ok()?;
            return out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned());
        }
        #[cfg(not(target_os = "macos"))]
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The program inside a bundle: the one `Info.plist` names, or else the best match in
/// `Contents/MacOS`.
pub fn executable(bundle: &Path, id: &str, name: &str) -> Option<PathBuf> {
    let macos = bundle.join("Contents/MacOS");
    if let Some(exe) = read_plist(&bundle.join("Contents/Info.plist")).as_deref().and_then(plist_executable) {
        let path = macos.join(exe);
        if path.is_file() {
            return Some(path);
        }
    }
    let files: Vec<PathBuf> = std::fs::read_dir(&macos)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| PathBuf::from(e.file_name()))
        .collect();
    let stem = bundle.file_stem().unwrap_or_default().to_string_lossy();
    spec::pick_executable(&files, id, &format!("{name} {stem}"), false).map(|f| macos.join(f))
}

/// The program to start for an install that holds `.app` bundles, or None when it has none.
/// The bundle that best matches the catalog id and name wins, as with plain programs.
pub fn resolve(installed: &Path, id: &str, name: &str) -> Option<Result<PathBuf, String>> {
    let bundles = list_bundles(installed);
    if bundles.is_empty() {
        return None;
    }
    // Rank bundles by name as if they were programs (`Foo.app` counts as `Foo`).
    let as_programs: Vec<PathBuf> = bundles.iter().map(|b| b.with_extension("")).collect();
    // Names with dots (versions) cannot be ranked; then the first that is not an
    // uninstaller or updater.
    let best = spec::pick_executable(&as_programs, id, name, false)
        .and_then(|p| bundles.iter().find(|b| b.with_extension("") == p))
        .or_else(|| bundles.iter().find(|b| !spec::not_the_game(b)))
        .unwrap_or(&bundles[0]);
    let bundle = installed.join(best);
    Some(executable(&bundle, id, name).ok_or_else(|| {
        format!("{name}'s app has no program inside. Reinstall it from the Store.")
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-bundle-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_app(root: &Path, app: &str, exe: &str, plist: Option<&str>) {
        let macos = root.join(app).join("Contents/MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        std::fs::write(macos.join(exe), b"bin").unwrap();
        if let Some(p) = plist {
            std::fs::write(root.join(app).join("Contents/Info.plist"), p).unwrap();
        }
    }

    #[test]
    fn reads_the_executable_name_from_info_plist() {
        let xml = "<dict>\n\t<key>CFBundleName</key>\n\t<string>DuckStation</string>\n\t<key>CFBundleExecutable</key>\n\t<string>DuckStation</string>\n</dict>";
        assert_eq!(plist_executable(xml).as_deref(), Some("DuckStation"));
        assert_eq!(plist_executable("<key>CFBundleExecutable</key><string>../evil</string>"), None);
        assert_eq!(plist_executable("<dict></dict>"), None);
    }

    #[test]
    fn finds_the_app_and_its_program() {
        let root = tmp("find");
        let plist = "<plist><dict><key>CFBundleExecutable</key><string>ares</string></dict></plist>";
        make_app(&root, "ares-v146/ares.app", "ares", Some(plist));
        make_app(&root, "ares-v146/Uninstall ares.app", "uninstall", None);
        // Bundles inside the app (helpers) are not listed.
        make_app(&root.join("ares-v146/ares.app/Contents/Frameworks"), "Helper.app", "Helper", None);
        assert_eq!(
            list_bundles(&root),
            [PathBuf::from("ares-v146/Uninstall ares.app"), PathBuf::from("ares-v146/ares.app")]
        );
        let exe = resolve(&root, "ares", "ares").unwrap().unwrap();
        assert_eq!(exe, root.join("ares-v146/ares.app/Contents/MacOS/ares"));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn without_a_plist_the_best_named_program_wins() {
        let root = tmp("noplist");
        make_app(&root, "PCSX2.app", "PCSX2", None);
        std::fs::write(root.join("PCSX2.app/Contents/MacOS/crashpad_handler"), b"x").unwrap();
        let exe = resolve(&root, "pcsx2", "PCSX2").unwrap().unwrap();
        assert_eq!(exe, root.join("PCSX2.app/Contents/MacOS/PCSX2"));
        // The install path may be the bundle itself.
        assert_eq!(resolve(&root.join("PCSX2.app"), "pcsx2", "PCSX2").unwrap().unwrap(), exe);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn dotted_names_skip_updaters() {
        let root = tmp("dots");
        make_app(&root, "Emu Updater 1.2.app", "updater", None);
        make_app(&root, "Emu 1.2.app", "Emu", None);
        let exe = resolve(&root, "x", "X").unwrap().unwrap();
        assert_eq!(exe, root.join("Emu 1.2.app/Contents/MacOS/Emu"));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn folders_without_apps_are_left_to_the_usual_search() {
        let root = tmp("none");
        std::fs::write(root.join("run.sh"), b"x").unwrap();
        assert!(resolve(&root, "x", "X").is_none());
        std::fs::remove_dir_all(root).ok();
    }
}
