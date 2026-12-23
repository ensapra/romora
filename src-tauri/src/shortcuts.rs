//! Game shortcuts for other front ends (iiSU, ES-DE, Daijishō, Playnite, the Start menu...).
//!
//! Every shortcut starts the game *through Romora*, so the usual Play flow runs: the save is
//! fetched before the game and synced after it. They live in the Shortcuts folder: on Windows
//! and Linux that is the Desktop itself unless the player picks another, where they sit side by
//! side; in any other folder, one folder per console named the way ES-DE names its systems (most
//! Android front ends read the same names):
//!
//! - Windows: `<Game>.lnk`, a normal shortcut to Romora with the game's link as its argument.
//! - Linux: `<Game>.desktop`, the same as a desktop entry.
//! - Android: `<Game>.romora`, a one-line text file holding the game's link. A front end opens it
//!   with Romora (an intent with the file's content:// link, see LaunchRequestPlugin.kt), the way
//!   it would hand a ROM to an emulator. docs/shortcuts.md shows the setup for each front end.
//!
//! On Windows and Linux a single game's Shortcut button puts it on the Desktop too, so it can be
//! double-clicked right away.
//!
//! The link is `romora://play/<game id>`. Romora never replaces or deletes a file it did not
//! write: the files it wrote are listed in `.romora-shortcuts.json` in the folder, or, for the
//! Desktop, in `desktop-shortcuts.json` in Romora's app data, so nothing extra lands there.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::library::{sanitize, Library};
use crate::storage::Place;

const SCHEME: &str = "romora://play/";
pub(crate) const MANIFEST: &str = ".romora-shortcuts.json";

/// A game to make a shortcut for, as the library lists it.
#[derive(Debug, Clone, Deserialize)]
pub struct ShortcutGame {
    pub id: String,
    pub name: String,
    pub platform: String,
}

#[derive(Debug, Default, Serialize)]
pub struct ShortcutReport {
    /// The folder the shortcuts went to: the Shortcuts folder, or the Desktop.
    pub folder: String,
    pub written: usize,
    /// Files that were already there and not written by Romora, left as they are.
    pub kept: Vec<String>,
}

/// The game's link: `romora://play/<id>`, with anything but plain characters percent-encoded.
pub fn link(game_id: &str) -> String {
    let mut out = String::from(SCHEME);
    for b in game_id.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The game id in a link, or in a text (a `.romora` file, a command line) that holds one.
pub fn parse_link(text: &str) -> Option<String> {
    let start = text.find(SCHEME)? + SCHEME.len();
    let raw: &str = text[start..].split(|c: char| c.is_whitespace() || c == '"' || c == '\'').next()?;
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let id = String::from_utf8(out).ok()?;
    (!id.is_empty()).then_some(id)
}

/// The folder a console's shortcuts go in: ES-DE's system name where it differs from RomM's.
pub fn console_folder(platform: &str) -> String {
    let slug = crate::platforms::slug_for_folder(platform);
    let name = match slug.as_str() {
        "ngc" => "gc",
        "3ds" => "n3ds",
        "dc" => "dreamcast",
        "sms" => "mastersystem",
        "sega32" => "sega32x",
        "lynx" => "atarilynx",
        "jaguar" => "atarijaguar",
        "sfam" => "sfc",
        "wonderswan-color" => "wonderswancolor",
        "neo-geo-pocket" => "ngp",
        "neo-geo-pocket-color" => "ngpc",
        "neogeoaes" | "neogeomvs" => "neogeo",
        "pokemon-mini" => "pokemini",
        "odyssey-2" => "odyssey2",
        "fds" => "fds",
        other => other,
    };
    sanitize(name)
}

/// What a shortcut file is on this device, or why there is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Lnk,
    Desktop,
    Romora,
}

fn format() -> Result<Format, String> {
    if cfg!(windows) {
        Ok(Format::Lnk)
    } else if cfg!(target_os = "android") {
        Ok(Format::Romora)
    } else if cfg!(target_os = "linux") {
        Ok(Format::Desktop)
    } else {
        Err("Shortcuts aren't available on this device yet.".into())
    }
}

impl Format {
    fn ext(self) -> &'static str {
        match self {
            Format::Lnk => "lnk",
            Format::Desktop => "desktop",
            Format::Romora => "romora",
        }
    }
}

/// The program a desktop shortcut starts: the AppImage itself when Romora runs from one.
fn program() -> Result<PathBuf, String> {
    if let Some(image) = std::env::var_os("APPIMAGE").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(image));
    }
    std::env::current_exe().map_err(|e| format!("Could not find Romora's program file: {e}"))
}

/// A desktop entry for the game (freedesktop spec: `%` in Exec is written `%%`, arguments are quoted).
fn desktop_entry(game: &ShortcutGame, program: &Path) -> String {
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('`', "\\`").replace('$', "\\$")).replace('%', "%%");
    let name = game.name.replace(['\n', '\r'], " ");
    format!(
        "[Desktop Entry]\nType=Application\nName={name}\nComment=Play with Romora\nExec={} {}\nIcon=romora\nTerminal=false\nCategories=Game;\nX-Romora-Game={}\n",
        quote(&program.to_string_lossy()),
        quote(&link(&game.id)),
        game.id.replace(['\n', '\r'], " "),
    )
}

fn write_file(format: Format, path: &Path, game: &ShortcutGame) -> Result<(), String> {
    let fail = |e: String| format!("Could not write {}: {e}", path.display());
    match format {
        Format::Romora => std::fs::write(path, format!("{}\n", link(&game.id))).map_err(|e| fail(e.to_string())),
        Format::Desktop => {
            std::fs::write(path, desktop_entry(game, &program()?)).map_err(|e| fail(e.to_string()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
            }
            Ok(())
        }
        Format::Lnk => write_lnk(path, game).map_err(fail),
    }
}

#[cfg(windows)]
fn write_lnk(path: &Path, game: &ShortcutGame) -> Result<(), String> {
    let program = program()?;
    let mut lnk = mslnk::ShellLink::new(&program).map_err(|e| e.to_string())?;
    lnk.set_arguments(Some(format!("\"{}\"", link(&game.id))));
    lnk.set_name(Some(format!("Play {} with Romora", game.name)));
    if let Some(dir) = program.parent() {
        lnk.set_working_dir(Some(dir.to_string_lossy().into_owned()));
    }
    lnk.set_icon_location(Some(program.to_string_lossy().into_owned()));
    lnk.create_lnk(path).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn write_lnk(_path: &Path, _game: &ShortcutGame) -> Result<(), String> {
    Err("Windows shortcuts are made on Windows only.".into())
}

/// The files Romora wrote under a folder, relative, with `/` separators.
fn read_manifest(manifest: &Path) -> BTreeSet<String> {
    std::fs::read(manifest).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Where shortcuts are written and how they are laid out.
struct Target<'a> {
    root: &'a Path,
    /// The list of files Romora wrote under `root`.
    manifest: PathBuf,
    /// One folder per console (the Shortcuts folder), or all side by side (the Desktop).
    by_console: bool,
}

impl<'a> Target<'a> {
    /// The Shortcuts folder: by console, with its list inside.
    fn shortcuts(root: &'a Path) -> Self {
        Self { root, manifest: root.join(MANIFEST), by_console: true }
    }

    /// The Desktop: side by side, the list kept in Romora's app data (`data_dir`).
    fn desktop(root: &'a Path, data_dir: &Path) -> Self {
        Self { root, manifest: desktop_manifest(data_dir), by_console: false }
    }

    /// Where the Shortcuts folder's shortcuts go: laid out for the Desktop when it is the Desktop.
    fn folder(root: &'a Path, data_dir: &Path) -> Self {
        if is_desktop(root) { Self::desktop(root, data_dir) } else { Self::shortcuts(root) }
    }
}

/// The list of shortcut files Romora put on the Desktop.
fn desktop_manifest(data_dir: &Path) -> PathBuf {
    data_dir.join("desktop-shortcuts.json")
}

fn is_desktop(dir: &Path) -> bool {
    desktop_dir().is_some_and(|d| d == dir)
}

/// Writes a shortcut per game into the target (`<console>/<name>.<ext>` or `<name>.<ext>`). A file
/// already there is only replaced when Romora wrote it before.
fn write_all(target: &Target, format: Format, games: &[ShortcutGame]) -> Result<ShortcutReport, String> {
    let root = target.root;
    std::fs::create_dir_all(root).map_err(|e| format!("Could not create {}: {e}", root.display()))?;
    let mut ours = read_manifest(&target.manifest);
    let mut report = ShortcutReport { folder: root.to_string_lossy().into_owned(), ..Default::default() };
    let mut first_error = None;
    for game in games {
        let file = format!("{}.{}", sanitize(&game.name), format.ext());
        let rel = if target.by_console { format!("{}/{file}", console_folder(&game.platform)) } else { file };
        let path = root.join(&rel);
        if path.exists() && !ours.contains(&rel) {
            report.kept.push(rel);
            continue;
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        }
        match write_file(format, &path, game) {
            Ok(()) => {
                ours.insert(rel);
                report.written += 1;
            }
            Err(e) => {
                log::warn!("{e}");
                first_error.get_or_insert(e);
            }
        }
    }
    let list = serde_json::to_vec_pretty(&ours).map_err(|e| e.to_string())?;
    if let Some(dir) = target.manifest.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&target.manifest, list).map_err(|e| format!("Could not write {}: {e}", target.manifest.display()))?;
    match first_error {
        Some(e) if report.written == 0 => Err(e),
        _ => Ok(report),
    }
}

/// Makes a shortcut for each game in the Shortcuts folder: side by side on the Desktop, else one
/// folder per console.
#[tauri::command]
pub async fn create_shortcuts(app: AppHandle, lib: State<'_, Library>, games: Vec<ShortcutGame>) -> Result<ShortcutReport, String> {
    let format = format()?;
    if cfg!(target_os = "android") && crate::platform::applications::shared_root(&app).is_none() {
        return Err("Front ends can only read shortcuts in shared storage: allow Romora \"All files access\" first.".into());
    }
    let root = lib.folder(Place::Shortcuts);
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || write_all(&Target::folder(&root, &data_dir), format, &games)).await.map_err(|e| e.to_string())?
}

/// The system's Desktop (a OneDrive-moved one on Windows, XDG's on Linux); none on phones.
pub(crate) fn desktop_dir() -> Option<PathBuf> {
    #[cfg(desktop)]
    return dirs::desktop_dir();
    #[cfg(not(desktop))]
    None
}

/// Puts a shortcut for each game on the Desktop (Windows and Linux), ready to double-click.
#[tauri::command]
pub async fn create_desktop_shortcuts(app: AppHandle, games: Vec<ShortcutGame>) -> Result<ShortcutReport, String> {
    let format = format()?;
    if format == Format::Romora {
        return Err("Android has no Desktop: use the Shortcuts folder.".into());
    }
    let desktop = desktop_dir().ok_or("Could not find the Desktop.")?;
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || write_all(&Target::desktop(&desktop, &data_dir), format, &games))
        .await
        .map_err(|e| e.to_string())?
}

// ---------- Opening a shortcut ----------

/// A game a shortcut asked to play, until the page takes it.
#[derive(Default)]
pub struct LaunchRequests(Mutex<Option<String>>);

impl LaunchRequests {
    /// Notes the game in `args` (a command line, or a file's text), if any, and tells the page.
    #[cfg(desktop)]
    pub fn offer<'a>(app: &AppHandle, args: impl IntoIterator<Item = &'a str>) -> Option<String> {
        let id = args.into_iter().find_map(parse_link)?;
        log::info!("Shortcut asked to play {id}");
        if let Some(state) = app.try_state::<LaunchRequests>() {
            *state.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.clone());
        }
        let _ = app.emit("launch-request", ());
        Some(id)
    }
}

/// The game a shortcut asked to play since the last call, once.
#[tauri::command(async)]
pub fn take_launch_request(app: AppHandle) -> Option<String> {
    #[cfg(target_os = "android")]
    android::take(&app);
    let state = app.try_state::<LaunchRequests>()?;
    let taken = state.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    taken
}

/// Android hands Romora the intent that opened it (a `.romora` file or a `romora://` link);
/// LaunchRequestPlugin.kt keeps the newest until asked.
#[cfg(target_os = "android")]
pub mod android {
    use super::LaunchRequests;
    use serde::Deserialize;
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    pub struct Plugin(PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::<Wry>::new("launch-request")
            .setup(|app, api| {
                let handle = api.register_android_plugin("dev.romora.app", "LaunchRequestPlugin")?;
                app.manage(Plugin(handle));
                Ok(())
            })
            .build()
    }

    #[derive(Deserialize)]
    struct Taken {
        text: Option<String>,
    }

    pub fn take(app: &AppHandle) {
        let Some(plugin) = app.try_state::<Plugin>() else { return };
        match plugin.0.run_mobile_plugin::<Taken>("take", ()) {
            Ok(Taken { text: Some(text) }) => {
                if let Some(id) = super::parse_link(&text) {
                    if let Some(state) = app.try_state::<LaunchRequests>() {
                        *state.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
                    }
                }
            }
            Ok(_) => {}
            Err(e) => log::warn!("Could not read what opened Romora: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str, name: &str, platform: &str) -> ShortcutGame {
        ShortcutGame { id: id.into(), name: name.into(), platform: platform.into() }
    }

    #[test]
    fn links_round_trip() {
        for id in ["romm:123", "folder:C:\\Games\\Zelda (USA).z64", "local:a b/ü%"] {
            assert_eq!(parse_link(&link(id)).as_deref(), Some(id));
            assert_eq!(parse_link(&format!("\"{}\"\n", link(id))).as_deref(), Some(id));
        }
        assert_eq!(link("romm:7"), "romora://play/romm:7");
        assert_eq!(parse_link("romora.exe --flag"), None);
        assert_eq!(parse_link("romora://play/"), None);
        assert_eq!(parse_link("romora://play/%G1"), None);
    }

    #[test]
    fn consoles_use_es_de_names() {
        assert_eq!(console_folder("ngc"), "gc");
        assert_eq!(console_folder("gc"), "gc");
        assert_eq!(console_folder("3ds"), "n3ds");
        assert_eq!(console_folder("snes"), "snes");
        assert_eq!(console_folder("ps1"), "psx");
    }

    #[test]
    fn desktop_entries_escape_exec() {
        let text = desktop_entry(&game("folder:a b%", "Zelda", "n64"), Path::new("/opt/Romora App/romora"));
        assert!(text.contains("Exec=\"/opt/Romora App/romora\" \"romora://play/folder:a%%20b%%25\"\n"), "{text}");
        assert!(text.contains("Name=Zelda\n"));
    }

    #[test]
    fn never_replaces_files_it_did_not_write() {
        let root = std::env::temp_dir().join(format!("romora-shortcuts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("snes")).unwrap();
        std::fs::write(root.join("snes/Mine.romora"), "player's file").unwrap();
        let games = [game("romm:1", "Mine", "snes"), game("romm:2", "Zelda: ALttP", "snes"), game("romm:3", "Mario 64", "n64")];
        let report = write_all(&Target::shortcuts(&root), Format::Romora, &games).unwrap();
        assert_eq!(report.written, 2);
        assert_eq!(report.kept, vec!["snes/Mine.romora".to_string()]);
        assert_eq!(std::fs::read_to_string(root.join("snes/Mine.romora")).unwrap(), "player's file");
        assert_eq!(std::fs::read_to_string(root.join("snes/Zelda_ ALttP.romora")).unwrap(), "romora://play/romm:2\n");
        // Its own files are rewritten on the next run.
        let again = write_all(&Target::shortcuts(&root), Format::Romora, &games).unwrap();
        assert_eq!((again.written, again.kept.len()), (2, 1));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_shortcuts_sit_side_by_side_with_their_list_elsewhere() {
        let base = std::env::temp_dir().join(format!("romora-desktop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let desktop = base.join("Desktop");
        std::fs::create_dir_all(&desktop).unwrap();
        std::fs::write(desktop.join("Mine.romora"), "player's file").unwrap();
        let data = base.join("data");
        let target = Target::desktop(&desktop, &data);
        let games = [game("romm:1", "Mine", "snes"), game("romm:2", "Mario 64", "n64")];
        let report = write_all(&target, Format::Romora, &games).unwrap();
        assert_eq!((report.written, report.kept.clone()), (1, vec!["Mine.romora".to_string()]));
        assert_eq!(std::fs::read_to_string(desktop.join("Mine.romora")).unwrap(), "player's file");
        assert!(desktop.join("Mario 64.romora").exists());
        assert!(!desktop.join(MANIFEST).exists());
        assert_eq!(read_manifest(&target.manifest), BTreeSet::from(["Mario 64.romora".to_string()]));
        assert_eq!(target.manifest, data.join("desktop-shortcuts.json"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
