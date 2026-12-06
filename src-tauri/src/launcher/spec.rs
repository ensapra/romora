//! What to run for a game: the program, its arguments and where it starts. Pure functions,
//! so every rule here is covered by unit tests without launching anything.

use std::path::{Path, PathBuf};

use crate::catalog::{AndroidLaunch, Build, Kind};
use crate::settings::WindowMode;

/// Values the `{…}` placeholders in a manifest stand for.
#[derive(Debug, Clone)]
pub struct Placeholders {
    pub rom: PathBuf,
    pub saves: PathBuf,
    pub install: PathBuf,
    /// Android: a `content://` link to the ROM that the emulator app is allowed to read.
    pub rom_uri: Option<String>,
    /// Android: Romora's shared folder, which other apps open by path.
    pub shared: Option<PathBuf>,
    /// Android: the app that is started.
    pub package: Option<String>,
    /// Android: the `cores` value for the game's console.
    pub core: Option<String>,
}

impl Placeholders {
    pub fn fill(&self, template: &str) -> String {
        let filled = template
            .replace("{rom}", &self.rom.to_string_lossy())
            .replace("{saves}", &self.saves.to_string_lossy())
            .replace("{install}", &self.install.to_string_lossy());
        let mut filled = match &self.rom_uri {
            Some(uri) => filled.replace("{rom_uri}", uri),
            None => filled,
        };
        if let Some(shared) = &self.shared {
            filled = filled.replace("{shared}", &shared.to_string_lossy());
        }
        if let Some(package) = &self.package {
            filled = filled.replace("{package}", package);
        }
        if let Some(core) = &self.core {
            filled = filled.replace("{core}", core);
        }
        filled
    }
}

/// A desktop program to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// The program's own folder: many emulators look for their files relative to it.
    pub cwd: PathBuf,
    /// Extra environment, e.g. the emulator's own config folders from auto-setup.
    pub env: Vec<(String, String)>,
    /// Completion files written by an asynchronously spawned build helper.
    #[cfg(not(target_os = "android"))]
    pub completion: Option<crate::recomp::Completion>,
}

/// An Android intent that hands the game to another app.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intent {
    pub package: String,
    pub activity: Option<String>,
    pub action: String,
    pub data: Option<String>,
    pub extras: Vec<(String, String)>,
}

/// A build's launch arguments before filling: the ones for the window mode, then its own,
/// or `{rom}` for emulators and nothing for ports.
pub fn arg_templates(build: &Build, kind: Kind, window: WindowMode) -> Vec<String> {
    let own = build.args.clone().unwrap_or_else(|| match kind {
        Kind::Emulator => vec!["{rom}".to_string()],
        Kind::Port => Vec::new(),
    });
    build.window.get(window).into_iter().flatten().cloned().chain(own).collect()
}

/// Arguments for a build, filled with the basic placeholders.
pub fn args(build: &Build, kind: Kind, window: WindowMode, values: &Placeholders) -> Vec<String> {
    arg_templates(build, kind, window).iter().map(|a| values.fill(a)).collect()
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn intent(android: &AndroidLaunch, values: &Placeholders) -> Intent {
    let data = android.data.as_deref().unwrap_or("{rom_uri}");
    Intent {
        package: android.package.clone(),
        activity: android.activity.clone(),
        action: android.action.clone().unwrap_or_else(|| "android.intent.action.VIEW".into()),
        data: (!data.is_empty()).then(|| values.fill(data)),
        extras: android.extras.iter().map(|(k, v)| (k.clone(), values.fill(v))).collect(),
    }
}

/// Files that ship with emulators but are never the thing to run.
const NOT_THE_GAME: &[&str] = &[
    "unins", "uninstall", "update", "updater", "crash", "redist", "vc_redist", "setup", "install", "helper",
    "dxsetup", "elevate", "7z", "unzip",
];

/// An uninstaller, updater or other helper by its name, never the thing to run.
pub fn not_the_game(path: &Path) -> bool {
    let n = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    NOT_THE_GAME.iter().any(|bad| n.starts_with(bad)) || n.contains("uninstall") || n.contains("updater")
}

fn is_program(path: &Path, windows: bool) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if windows {
        name.ends_with(".exe")
    } else {
        name.ends_with(".appimage") || name.ends_with(".x86_64") || name.ends_with(".sh") || !name.contains('.')
    }
}

fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 2)
        .map(str::to_lowercase)
        .collect()
}

/// Picks the program to run among the files of an install, given as paths relative to it.
///
/// `executables` lists every candidate (on Linux, files with an execute bit). The best one
/// shares the most words with the catalog id and name, is not an uninstaller or updater,
/// and sits closest to the top of the folder.
pub fn pick_executable(files: &[PathBuf], id: &str, name: &str, windows: bool) -> Option<PathBuf> {
    let wanted: Vec<String> = tokens(id).into_iter().chain(tokens(name)).collect();
    files
        .iter()
        .filter(|p| is_program(p, windows))
        .filter(|p| !not_the_game(p))
        .max_by_key(|p| {
            let n = p.file_stem().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            let matches = wanted.iter().filter(|w| n.contains(w.as_str())).count() as i64;
            let depth = p.components().count() as i64;
            // Prefer name matches, then shallow files, then shorter names.
            (matches * 100 - depth * 10, -(n.len() as i64))
        })
        .cloned()
}

/// Every file under `root` (a few levels deep) that could be a program, relative to `root`.
pub fn list_programs(root: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && depth < 3 {
                walk(root, &path, depth + 1, out);
            } else if t.is_file() && executable(&path) {
                if let Ok(rel) = path.strip_prefix(root) {
                    out.push(rel.to_path_buf());
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, 0, &mut out);
    out.sort();
    out
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
        || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("appimage"))
}

#[cfg(not(unix))]
fn executable(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

/// The program for an installed recomp or emulator. `installed` is the install's recorded
/// path: the unpacked folder, or the downloaded file itself (an AppImage or exe).
pub fn resolve_program(installed: &Path, build: &Build, id: &str, name: &str) -> Result<PathBuf, String> {
    if installed.is_file() {
        if !is_program(installed, cfg!(windows)) {
            let file = installed.file_name().unwrap_or_default().to_string_lossy();
            return Err(format!("Romora cannot unpack {file} yet, so {name} cannot start. Pick another way to play."));
        }
        return Ok(installed.to_path_buf());
    }
    if let Some(exe) = &build.executable {
        let path = installed.join(exe);
        // The manifest is trusted, but keep it inside the install.
        if exe.contains("..") || !path.exists() {
            return Err(format!("{name} is installed, but {exe} is missing. Reinstall it from the Store."));
        }
        // macOS: `executable` may name the app bundle to start.
        if path.is_dir() {
            return super::bundle::resolve(&path, id, name)
                .unwrap_or_else(|| Err(format!("{name} is installed, but {exe} is not an app. Reinstall it from the Store.")));
        }
        return Ok(path);
    }
    if cfg!(target_os = "macos") {
        if let Some(found) = super::bundle::resolve(installed, id, name) {
            return found;
        }
    }
    pick_executable(&list_programs(installed), id, name, cfg!(windows))
        .map(|rel| installed.join(rel))
        .ok_or_else(|| format!("Could not find the program to run in {name}'s folder. Reinstall it from the Store."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> Placeholders {
        Placeholders {
            rom: "/g/n64/Zelda.z64".into(),
            saves: "/s/n64/Zelda".into(),
            install: "/e/x".into(),
            rom_uri: Some("content://app.romora.fileprovider/roms/n64/Zelda.z64".into()),
            shared: None,
            package: None,
            core: None,
        }
    }

    #[test]
    fn emulators_get_the_rom_by_default_recomps_get_nothing() {
        let build = Build::default();
        assert_eq!(args(&build, Kind::Emulator, WindowMode::Fullscreen, &values()), ["/g/n64/Zelda.z64"]);
        assert!(args(&build, Kind::Port, WindowMode::Fullscreen, &values()).is_empty());
    }

    #[test]
    fn fills_placeholders_in_custom_args() {
        let build = Build { args: Some(vec!["-batch".into(), "--".into(), "{rom}".into(), "--saves={saves}".into()]), ..Default::default() };
        assert_eq!(args(&build, Kind::Emulator, WindowMode::Fullscreen, &values()), ["-batch", "--", "/g/n64/Zelda.z64", "--saves=/s/n64/Zelda"]);
    }

    #[test]
    fn window_mode_arguments_come_first() {
        let window = crate::settings::PerWindowMode {
            fullscreen: Some(vec!["-fullscreen".to_string()]),
            windowed: Some(vec!["-nofullscreen".to_string()]),
            ..Default::default()
        };
        let build = Build { args: Some(vec!["-batch".into(), "{rom}".into()]), window, ..Default::default() };
        let run = |mode| args(&build, Kind::Emulator, mode, &values());
        assert_eq!(run(WindowMode::Fullscreen), ["-fullscreen", "-batch", "/g/n64/Zelda.z64"]);
        assert_eq!(run(WindowMode::Borderless), ["-fullscreen", "-batch", "/g/n64/Zelda.z64"]);
        assert_eq!(run(WindowMode::Windowed), ["-nofullscreen", "-batch", "/g/n64/Zelda.z64"]);
        // Entries that cannot be asked for a window mode start as they always did.
        assert_eq!(args(&Build::default(), Kind::Emulator, WindowMode::Windowed, &values()), ["/g/n64/Zelda.z64"]);
    }

    fn plain_launch(package: &str) -> AndroidLaunch {
        AndroidLaunch {
            package: package.into(),
            activity: None,
            action: None,
            data: None,
            extras: Default::default(),
            rom_path: false,
            cores: Default::default(),
            config: None,
        }
    }

    #[test]
    fn fills_android_shared_folder_core_and_package() {
        let a = AndroidLaunch {
            extras: [("LIBRETRO".to_string(), "/data/data/{package}/cores/{core}_libretro_android.so".to_string()), ("CONFIGFILE".to_string(), "{shared}/retroarch/retroarch.cfg".to_string())].into(),
            ..plain_launch("com.retroarch.aarch64")
        };
        let v = Placeholders { shared: Some("/storage/emulated/0/Romora".into()), package: Some("com.retroarch.aarch64".into()), core: Some("mgba".into()), ..values() };
        assert_eq!(
            intent(&a, &v).extras,
            [
                ("CONFIGFILE".to_string(), "/storage/emulated/0/Romora/retroarch/retroarch.cfg".to_string()),
                ("LIBRETRO".to_string(), "/data/data/com.retroarch.aarch64/cores/mgba_libretro_android.so".to_string())
            ]
        );
    }

    #[test]
    fn builds_android_intents() {
        let a = AndroidLaunch {
            package: "com.retroarch".into(),
            activity: Some("com.retroarch.browser.retroactivity.RetroActivityFuture".into()),
            action: None,
            data: Some(String::new()),
            extras: [("ROM".to_string(), "{rom}".to_string())].into(),
            ..plain_launch("com.retroarch")
        };
        let i = intent(&a, &values());
        assert_eq!(i.action, "android.intent.action.VIEW");
        assert_eq!(i.data, None);
        assert_eq!(i.extras, [("ROM".to_string(), "/g/n64/Zelda.z64".to_string())]);

        let plain = plain_launch("org.ppsspp.ppsspp");
        // Apps get a content:// link by default: they cannot read Romora's folders directly.
        assert_eq!(intent(&plain, &values()).data.as_deref(), Some("content://app.romora.fileprovider/roms/n64/Zelda.z64"));
    }

    #[test]
    fn picks_the_main_exe_on_windows() {
        let files: Vec<PathBuf> = ["unins000.exe", "duckstation-qt-x64-ReleaseLTCG.exe", "updater.exe", "tools/dump.exe", "readme.txt"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(pick_executable(&files, "duckstation", "DuckStation", true), Some(PathBuf::from("duckstation-qt-x64-ReleaseLTCG.exe")));
    }

    #[test]
    fn prefers_a_name_match_over_a_shallower_file() {
        let files: Vec<PathBuf> = ["helper.exe", "Zelda64Recompiled/Zelda64Recompiled.exe", "other.exe"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(
            pick_executable(&files, "zelda64recomp", "Zelda 64: Recompiled", true),
            Some(PathBuf::from("Zelda64Recompiled/Zelda64Recompiled.exe"))
        );
    }

    #[test]
    fn linux_skips_libraries() {
        let files: Vec<PathBuf> = ["lib/libfoo.so", "Zelda64Recompiled", "zelda.sh"].iter().map(PathBuf::from).collect();
        assert_eq!(pick_executable(&files, "zelda64recomp", "Zelda 64: Recompiled", false), Some(PathBuf::from("Zelda64Recompiled")));
    }

    #[test]
    fn nothing_to_run() {
        assert_eq!(pick_executable(&[PathBuf::from("readme.txt")], "x", "X", true), None);
    }
}
