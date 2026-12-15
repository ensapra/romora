//! Emulator auto-setup: before a game starts, Romora makes sure the emulator has the BIOS
//! files it needs and writes the settings from its catalog entry into the emulator's own
//! config file, so the game opens fullscreen, finds its BIOS, saves where sync can see them
//! and takes a controller without the player opening the emulator's menus.
//!
//! Everything an emulator needs is data in its Addon entry (`setup` and `bios`, usually from
//! Addons such as Romora's own), so supporting another emulator is a data change, not a code change.
//!
//! - `values`: the `{placeholders}` and what they stand for
//! - `ini`, `config`: editing config files in place
//! - `bios`: checking for BIOS files; `firmware`: getting them from RomM
//! - `achievements`: the player's RetroAchievements sign-in, for emulators that support it

pub mod achievements;
mod bios;
pub(crate) mod config;
pub mod firmware;
pub(crate) mod ini;
pub mod sync;
mod values;

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::catalog::{self, ConfigFormat, Kind, Manifest, Setup};
use crate::settings::WindowMode;

pub use values::Values;

/// Folder under the emulators folder holding Linux and macOS emulators' own config and data, kept
/// apart from the install so updates do not wipe the player's settings.
/// Where older Romora kept emulators' own config and data folders: `<emulators>/.profiles/<id>/`.
const PROFILES_DIR: &str = ".profiles";
/// The value naming that old folder, only for bringing its data in.
const LEGACY_PROFILE: &str = "legacy_profile";

/// Checks the `[setup]` and `[[bios]]` parts of a manifest when the catalog is read.
pub fn validate(m: &Manifest) -> Result<(), String> {
    let ids: Vec<&str> = m.bios.iter().filter_map(|b| b.id.as_deref()).collect();
    let check_with = |text: &str, ra: bool, user_dirs: bool| -> Result<(), String> {
        let known = |n: &str| {
            (values::is_known(n, &ids) && (user_dirs || !values::USER_DIRS.contains(&n))) || (ra && values::RA.contains(&n))
        };
        match values::names(text).into_iter().find(|n| !known(n)) {
            Some(bad) => Err(format!("unknown placeholder `{{{bad}}}` in `{text}`")),
            None => Ok(()),
        }
    };
    let check = |text: &str| check_with(text, false, false);
    let check_path = |what: &str, path: &str| -> Result<(), String> {
        check_with(path, false, what == "config path" || what == "[[bios]] place")?;
        if !path.starts_with('{') || path.contains("..") {
            return Err(format!("{what} `{path}` must start with a folder placeholder such as {{program_dir}}"));
        }
        if path.contains("{config_dir}") {
            return Err(format!("{what} `{path}` cannot use {{config_dir}}"));
        }
        Ok(())
    };
    for b in &m.bios {
        if b.files.is_empty() {
            return Err(format!("[[bios]] {} lists no files", b.name));
        }
        for path in b.place.values() {
            check_path("[[bios]] place", path)?;
        }
    }
    for build in &m.builds {
        if build.platform == "android" && build.window.all().next().is_some() {
            return Err("android builds cannot have window arguments: the emulator app decides".into());
        }
        for arg in build.args.iter().flatten().chain(build.window.all().flatten()) {
            // `{rom_uri}` is Android's, and Android builds have no arguments to fill.
            let bad = values::names(arg)
                .into_iter()
                .find(|n| !(values::is_known(n, &ids) && *n != "config_dir" && !values::USER_DIRS.contains(n)));
            if let Some(bad) = bad {
                return Err(format!("unknown placeholder `{{{bad}}}` in launch argument `{arg}`"));
            }
        }
    }
    let Some(setup) = &m.setup else { return Ok(()) };
    if !setup.config.is_empty() && setup.format.is_none() {
        return Err("[setup] lists config files but no format".into());
    }
    for path in setup.config.values() {
        check_path("config path", path)?;
    }
    for file in &setup.sync {
        if file.keys.is_empty() || file.keys.values().any(Vec::is_empty) {
            return Err("[setup.sync] names a file without keys".into());
        }
        if file.format.or(setup.format).is_none() {
            return Err("[setup.sync] needs a format".into());
        }
        if file.config.is_empty() && setup.config.is_empty() {
            return Err("[setup.sync] needs config files".into());
        }
        for (platform, path) in &file.config {
            // Android apps keep their settings in their own storage: only Romora's shared
            // folder is reachable there.
            if platform == "android" {
                if !path.starts_with("{shared}/") || path.contains("..") || values::names(path).len() != 1 {
                    return Err(format!("android sync file `{path}` must be inside {{shared}}/"));
                }
                continue;
            }
            check_path("config path", path)?;
        }
    }
    for p in &setup.portable {
        let name = p.strip_suffix('/').unwrap_or(p);
        if name.is_empty() || name.contains(['/', '\\']) || name.contains("..") {
            return Err(format!("portable entry `{p}` must be a plain file or folder name"));
        }
    }
    // Portable folders and adopted data live inside the install; old data comes only from the
    // player's own folders.
    let in_install = |what: &str, path: &str| -> Result<(), String> {
        let inside = ["{install}", "{program_dir}", "{config_home}", "{data_home}", "{cache_home}", "{profile_home}"];
        if !inside.iter().any(|p| path.starts_with(p)) || path.contains("..") {
            return Err(format!("{what} `{path}` must be inside the install ({{install}}, {{program_dir}} or its own folders such as {{config_home}})"));
        }
        check(path)
    };
    for vars in setup.env.values() {
        for (var, path) in vars {
            if var.is_empty() || !var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err(format!("environment variable `{var}` must be letters, digits and _"));
            }
            in_install("environment folder", path)?;
        }
    }
    for adopt in setup.adopt.values().flatten() {
        in_install("adopt destination", &adopt.to)?;
        // `{borealis_data:Org/App}`: wherever a borealis program (Dusklight) kept its data.
        let borealis = adopt.from.starts_with(BOREALIS_DATA);
        if !borealis {
            check_with(&adopt.from, false, true)?;
        }
        let user_dir = borealis || values::names(&adopt.from).first().is_some_and(|n| values::USER_DIRS.contains(n));
        if !adopt.from.starts_with('{') || !user_dir || adopt.from.contains("..") {
            return Err(format!("adopt source `{}` must start with one of the player's folders such as {{local_app_data}}", adopt.from));
        }
    }
    fn strings<'a>(t: &'a toml::Table, out: &mut Vec<&'a str>) {
        for v in t.values() {
            match v {
                toml::Value::String(s) => out.push(s),
                toml::Value::Table(t) => strings(t, out),
                _ => {}
            }
        }
    }
    let mut all = Vec::new();
    strings(&setup.always, &mut all);
    strings(&setup.defaults, &mut all);
    for t in setup.window.all() {
        strings(t, &mut all);
    }
    all.into_iter().try_for_each(check)?;
    if let Some(ra) = &setup.achievements {
        let mut all = Vec::new();
        strings(&ra.values, &mut all);
        all.into_iter().try_for_each(|t| check_with(t, true, false))?;
        if let Some(file) = &ra.token_file {
            check(file)?;
            if !file.starts_with('{') {
                return Err(format!("token file `{file}` must start with a folder placeholder such as {{config_dir}}"));
            }
        }
    }
    Ok(())
}

/// Everything about one launch that setup needs.
pub struct Launch<'a> {
    pub manifest: &'a Manifest,
    /// Device platform id, e.g. `windows-x86_64`.
    pub platform: &'a str,
    /// The game's console (RomM platform slug).
    pub system: &'a str,
    /// The program Romora starts, and the folder it was installed in.
    pub program: &'a Path,
    pub install: &'a Path,
    pub rom: &'a Path,
    /// The game's own save folder.
    pub saves: &'a Path,
    /// The player's emulators folder (Linux profiles live there).
    pub emulators: &'a Path,
    /// The BIOS folder for the game's console.
    pub bios_dir: &'a Path,
    /// The player's RetroAchievements sign-in, when they have one.
    pub achievements: Option<&'a achievements::Login>,
    /// How the player wants the game window.
    pub window: WindowMode,
    /// The installed release of the emulator (its tag, without a leading `v`), for config
    /// files that record which version wrote them.
    pub app_version: &'a str,
}

impl Launch<'_> {
    fn values(&self) -> Values {
        let mut v = folder_values(&self.manifest.id, self.program, self.install, self.emulators);
        v.set("saves", self.saves)
            .set("bios", self.bios_dir)
            .set("rom", self.rom)
            .set("rom_dir", self.rom.parent().unwrap_or(Path::new("")));
        v.set_text("app_version", self.app_version);
        // Every BIOS with an id, each in its own console's folder: a multi-system emulator
        // may be told where a console's BIOS is while it runs a game for another one.
        for b in &self.manifest.bios {
            if let Some(id) = &b.id {
                let dir = self.bios_dir_for(&b.system);
                let file = bios::find(b, &dir).unwrap_or_else(|| dir.join(&b.files[0]));
                v.set(&format!("bios.{id}"), &file);
            }
        }
        v
    }

    /// The BIOS folder of `system`, beside the game's console's own.
    fn bios_dir_for(&self, system: &str) -> PathBuf {
        if system == self.system {
            return self.bios_dir.to_path_buf();
        }
        self.bios_dir.parent().unwrap_or(self.bios_dir).join(crate::library::sanitize(system))
    }
}

/// The folder placeholders of an installed program, game or not: everything a config path
/// may use.
pub fn folder_values(id: &str, program: &Path, install: &Path, emulators: &Path) -> Values {
    let mut v = Values::default();
    // The program's own folders live inside its install, like everything else it keeps.
    // Older Romora kept them in `<emulators>/.profiles/<id>/`: brought in once (`configure`).
    v.set("install", install)
        .set("program_dir", program.parent().unwrap_or(install))
        .set(LEGACY_PROFILE, &emulators.join(PROFILES_DIR).join(id));
    for (name, dir) in own_folders(install) {
        v.set(name, &dir);
    }
    // The player's own folders. Left unset where the system has none, so a path using
    // one fails to fill and that config is skipped.
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    for (name, var) in [("home", home), ("app_data", "APPDATA"), ("local_app_data", "LOCALAPPDATA")] {
        if let Some(dir) = std::env::var_os(var).filter(|d| !d.is_empty()) {
            v.set(name, Path::new(&dir));
        }
    }
    v
}

/// The program's own config, data, cache and (macOS) home folders inside its install, by
/// placeholder name.
pub fn own_folders(install: &Path) -> [(&'static str, PathBuf); 4] {
    [
        ("config_home", install.join("config")),
        ("data_home", install.join("data")),
        ("cache_home", install.join("cache")),
        ("profile_home", install.join("home")),
    ]
}

/// Where a config path template points for this program. None when it is in one of the
/// player's own folders and this system has none, or the program runs in portable mode
/// (`portable.txt` beside it) and so reads its own folder instead.
pub fn config_path(template: &str, values: &Values, program: &Path, install: &Path) -> Result<Option<PathBuf>, String> {
    let in_user_dir = values::names(template).iter().any(|n| values::USER_DIRS.contains(n));
    if in_user_dir && program.parent().unwrap_or(install).join("portable.txt").is_file() {
        return Ok(None);
    }
    match values.fill(template) {
        Err(_) if in_user_dir => Ok(None),
        filled => Ok(Some(PathBuf::from(filled?))),
    }
}

/// Launch arguments with their placeholders filled: everything setup values may use except
/// `{config_dir}`, such as `{bios.<id>}` for emulators told their BIOS on the command line.
pub fn fill_args(l: &Launch, templates: &[String]) -> Result<Vec<String>, String> {
    let values = l.values();
    templates.iter().map(|t| values.fill(t)).collect()
}

/// A required BIOS, firmware or key file that is not there.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MissingFile {
    /// What it is, e.g. "a PlayStation BIOS".
    pub name: String,
    /// Accepted file names (`*` matches anything).
    pub files: Vec<String>,
    pub hint: Option<String>,
}

/// Why a game cannot start yet: required files are missing. The player puts them in
/// `folder`, or signs in to RomM again (`sign_in`) so Romora can fetch them.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MissingBios {
    pub emulator: String,
    /// Console (RomM platform slug).
    pub system: String,
    pub missing: Vec<MissingFile>,
    pub folder: String,
    pub sign_in: bool,
    /// The whole story in one sentence, for a notice.
    pub message: String,
}

/// Whether this emulator uses any BIOS, firmware or key files for a console.
pub fn uses_bios(m: &Manifest, system: &str) -> bool {
    bios::for_system(&m.bios, system).next().is_some()
}

/// Checks the BIOS folder for a console. `sign_in`: RomM may have what is missing, but
/// this sign-in is not allowed to read firmware.
pub fn check_bios(m: &Manifest, system: &str, dir: &Path, sign_in: bool) -> Result<(), MissingBios> {
    let missing = bios::missing(&m.bios, system, dir);
    if missing.is_empty() {
        return Ok(());
    }
    let _ = std::fs::create_dir_all(dir);
    let message = if sign_in { bios::sign_in_message(&m.name, &missing) } else { bios::message(&m.name, &missing, dir) };
    Err(MissingBios {
        emulator: m.name.clone(),
        system: system.to_string(),
        missing: missing.iter().map(|b| MissingFile { name: b.name.clone(), files: b.files.clone(), hint: b.hint.clone() }).collect(),
        folder: dir.to_string_lossy().into_owned(),
        sign_in,
        message,
    })
}

/// Environment for the emulator process.
pub type Env = Vec<(String, String)>;

fn uses_profile(template: &str) -> bool {
    ["{config_home}", "{data_home}", "{cache_home}", "{profile_home}"].iter().any(|p| template.contains(p))
}

/// Gets the emulator ready for this game: portable mode, its config file, and BIOS files
/// copied where it wants them. Returns the environment the emulator must start with
/// (Linux: its own config and data folders; macOS: its own home folder).
pub fn configure(l: &Launch) -> Result<Env, String> {
    let mut values = l.values();
    let mut profile = false;

    if let Some(setup) = &l.manifest.setup {
        // Before anything is written there, so the program's old settings come along: first
        // what older Romora kept in `.profiles`, then what the program kept on its own.
        adopt_legacy_profile(&values);
        adopt(setup.adopt_for(l.platform), &values);
        // Ports on Linux too. Never inside a macOS app bundle, which would break its signature.
        if l.platform.starts_with("windows") || (l.manifest.kind == Kind::Port && l.platform.starts_with("linux")) {
            let dir = l.program.parent().unwrap_or(l.install);
            for marker in &setup.portable {
                let result = match marker.strip_suffix('/') {
                    Some(folder) => std::fs::create_dir_all(dir.join(folder)),
                    None if dir.join(marker).exists() => Ok(()),
                    None => std::fs::write(dir.join(marker), b""),
                };
                result.map_err(|e| format!("Could not turn on portable mode: {e}"))?;
            }
        }
        if let (Some(template), Some(format)) = (setup.config_for(l.platform), setup.format) {
            profile |= uses_profile(template);
            std::fs::create_dir_all(l.saves).map_err(|e| format!("Could not create the save folder: {e}"))?;
            std::fs::create_dir_all(l.bios_dir).map_err(|e| format!("Could not create the BIOS folder: {e}"))?;
            // Skipped: a path in one of the player's own folders when this system has none, or
            // when the program runs in portable mode (`portable.txt` beside it) and so reads its
            // own folder instead; and with `only_existing`, a file the program has not made yet.
            let path = config_path(template, &values, l.program, l.install)?.filter(|p| !setup.only_existing || p.is_file());
            if let Some(path) = path {
                values.set("config_dir", path.parent().unwrap_or(Path::new("")));
                let mut extra = match setup.window.get(l.window) {
                    Some(t) => config::entries(t, &values)?,
                    None => Vec::new(),
                };
                let signed_in = match (&setup.achievements, l.achievements) {
                    (Some(ra), Some(login)) => {
                        let portable = template.starts_with("{program_dir}");
                        achievements::add_values(&mut values, login, portable);
                        achievements::entries(ra, &values)
                    }
                    _ => None,
                };
                if let Some((entries, _)) = &signed_in {
                    extra.extend_from_slice(entries);
                }
                match write_settings(setup, format, &path, &values, &extra) {
                    // Only the window setting was at stake (ports): the game still starts.
                    Err(e) if setup.always.is_empty() && setup.defaults.is_empty() && setup.achievements.is_none() => {
                        eprintln!("Window setting not applied: {e}")
                    }
                    other => other?,
                }
                if let Some((_, Some(file))) = &signed_in {
                    achievements::write_token_file(file, l.achievements.map(|a| a.token.as_str()).unwrap_or_default())?;
                }
            }
        }
    }

    for b in bios::for_system(&l.manifest.bios, l.system) {
        let Some(template) = b.place_for(l.platform) else { continue };
        profile |= uses_profile(template);
        let Some(file) = bios::find(b, l.bios_dir) else { continue };
        // In the player's own folders: skipped where this system has none, a file already
        // there is theirs and stays, and a failure never stops the game.
        let in_user_dir = values::names(template).iter().any(|n| values::USER_DIRS.contains(n));
        let filled = match values.fill(template) {
            Err(_) if in_user_dir => continue,
            filled => PathBuf::from(filled?),
        };
        let dest = if template.ends_with('/') { filled.join(file.file_name().unwrap_or_default()) } else { filled };
        if !in_user_dir {
            bios::place(&file, &dest)?;
        } else if !dest.exists() {
            if let Err(e) = bios::place(&file, &dest) {
                log::warn!("BIOS not placed for {}: {e}", l.manifest.name);
            }
        }
    }

    let mut env = Vec::new();
    let linux = l.platform.starts_with("linux");
    profile |= linux && l.manifest.setup.as_ref().is_some_and(|s| s.profile);
    if profile {
        // macOS apps keep settings under `$HOME/Library`; Linux ones follow the XDG folders.
        let vars: &[(&str, &str)] = if l.platform.starts_with("macos") {
            &[("HOME", "profile_home")]
        } else {
            &[("XDG_CONFIG_HOME", "config_home"), ("XDG_DATA_HOME", "data_home"), ("XDG_CACHE_HOME", "cache_home")]
        };
        for &(var, name) in vars {
            let dir = values.fill(&format!("{{{name}}}"))?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {dir}: {e}"))?;
            env.push((var.to_string(), dir));
        }
    }
    // Where the program keeps its data, when it is told by a variable (ports: `SHIP_HOME`).
    for (var, template) in l.manifest.setup.as_ref().and_then(|s| s.env_for(l.platform)).into_iter().flatten() {
        let dir = values.fill(template)?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {dir}: {e}"))?;
        env.push((var.clone(), dir));
    }
    Ok(env)
}

/// Adopt sources may name a borealis program's data folder (see `launcher::app_data`).
const BOREALIS_DATA: &str = "{borealis_data:";

/// Brings the folders older Romora kept in `<emulators>/.profiles/<id>/` into the install,
/// once, when there are any.
fn adopt_legacy_profile(values: &Values) {
    let Ok(old) = values.fill(&format!("{{{LEGACY_PROFILE}}}")) else { return };
    let legacy: Vec<catalog::Adopt> = [("config", "config_home"), ("data", "data_home"), ("home", "profile_home")]
        .into_iter()
        .filter(|(sub, _)| Path::new(&old).join(sub).is_dir())
        .map(|(sub, new)| catalog::Adopt { from: format!("{{{LEGACY_PROFILE}}}/{sub}"), to: format!("{{{new}}}") })
        .collect();
    adopt(&legacy, values);
}

/// Lists, inside an adopt destination, the sources already brought in.
const ADOPTED_FILE: &str = ".romora-adopted";

/// Brings data a program kept in the player's own folders into its portable place, once per
/// source: files already there win, and the original folder is left as it was. A failure is
/// logged and never stops the game.
fn adopt(list: &[catalog::Adopt], values: &Values) {
    for a in list {
        let Ok(to) = values.fill(&a.to) else { continue };
        let from = match (a.from.starts_with(BOREALIS_DATA), values.fill("{program_dir}")) {
            (true, Ok(program_dir)) => crate::launcher::app_data::fill(&a.from, Path::new(&program_dir)),
            _ => a.from.clone(),
        };
        let Ok(from) = values.fill(&from) else { continue };
        let (from, to) = (PathBuf::from(from), PathBuf::from(to));
        let record = to.join(ADOPTED_FILE);
        let done = std::fs::read_to_string(&record).unwrap_or_default();
        if done.lines().any(|line| line == a.from) || from.starts_with(&to) || to.starts_with(&from) {
            continue;
        }
        let copied = if from.is_dir() { copy_missing(&from, &to) } else { std::fs::create_dir_all(&to) };
        let recorded = copied.and_then(|()| {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&record)?;
            writeln!(file, "{}", a.from)
        });
        if let Err(e) = recorded {
            log::warn!("Could not bring {} into {}: {e}", from.display(), to.display());
        }
    }
}

/// Copies the files of `from` that `to` lacks, folder by folder. Links are skipped.
fn copy_missing(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let dest = to.join(entry.file_name());
        if kind.is_dir() {
            copy_missing(&entry.path(), &dest)?;
        } else if kind.is_file() && std::fs::symlink_metadata(&dest).is_err() {
            std::fs::copy(entry.path(), &dest)?;
        }
    }
    Ok(())
}

/// Applies a setup's values (and `extra` ones written every time) to the config file at
/// `path`, rewriting it only on change.
fn write_settings(setup: &Setup, format: ConfigFormat, path: &Path, values: &Values, extra: &[config::Entry]) -> Result<(), String> {
    let current = match std::fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Could not read {}: {e}", path.display())),
    };
    let mut always = config::entries(&setup.always, values)?;
    always.extend_from_slice(extra);
    let defaults = config::entries(&setup.defaults, values)?;
    let next = config::apply(format, &current, &always, &defaults)
        .map_err(|e| format!("Could not update {}: {e}", path.display()))?;
    if next == current {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("romora-tmp");
    std::fs::write(&tmp, next).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{self, Kind};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-setup-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn duckstation() -> Manifest {
        catalog::tests::profile("duckstation")
    }

    #[test]
    fn bundled_entries_are_valid() {
        // `profile()` panics on an invalid entry; also check setups exist where promised.
        for id in ["duckstation", "pcsx2", "mgba", "ppsspp", "xemu"] {
            let m = catalog::tests::profile(id);
            assert_eq!(m.kind, Kind::Emulator);
            assert!(m.setup.is_some(), "{id} has no [setup]");
        }
    }

    #[test]
    fn rejects_unknown_placeholders_and_bad_portable_names() {
        let mut m = duckstation();
        m.setup.as_mut().unwrap().always.insert("x".into(), toml::Value::String("{bois}".into()));
        assert!(validate(&m).unwrap_err().contains("{bois}"));
        let mut m = duckstation();
        m.setup.as_mut().unwrap().portable = vec!["../x".into()];
        assert!(validate(&m).is_err());
        let mut m = duckstation();
        m.builds[0].args = Some(vec!["{home}/x".into()]);
        assert!(validate(&m).unwrap_err().contains("{home}"), "the player's folders are for config paths only");
        let mut m = duckstation();
        m.builds[0].platform = "android".into();
        assert!(validate(&m).unwrap_err().contains("window"));
    }

    #[test]
    fn rejects_portable_folders_outside_the_install() {
        let mut m = duckstation();
        m.setup.as_mut().unwrap().env.insert("linux-x86_64".into(), [("SHIP_HOME".to_string(), "{home}/soh".to_string())].into());
        assert!(validate(&m).unwrap_err().contains("inside the install"));
        let mut m = duckstation();
        m.setup.as_mut().unwrap().env.insert("linux-x86_64".into(), [("BAD NAME".to_string(), "{program_dir}".to_string())].into());
        assert!(validate(&m).is_err());
        let mut m = duckstation();
        m.setup.as_mut().unwrap().adopt.insert("*".into(), vec![catalog::Adopt { from: "{program_dir}/x".into(), to: "{program_dir}".into() }]);
        assert!(validate(&m).unwrap_err().contains("player's folders"));
        let mut m = duckstation();
        m.setup.as_mut().unwrap().adopt.insert("*".into(), vec![catalog::Adopt { from: "{home}/x".into(), to: "{home}/y".into() }]);
        assert!(validate(&m).unwrap_err().contains("inside the install"));
    }

    fn port_launch<'a>(m: &'a Manifest, root: &'a Path, program: &'a Path, install: &'a Path) -> Launch<'a> {
        Launch {
            manifest: m,
            app_version: "",
            platform: "linux-x86_64",
            system: "n64",
            program,
            install,
            rom: program,
            saves: Box::leak(root.join("saves").into_boxed_path()),
            emulators: Box::leak(root.join("emulators").into_boxed_path()),
            bios_dir: Box::leak(root.join("bios").into_boxed_path()),
            achievements: None,
            window: WindowMode::Fullscreen,
        }
    }

    #[test]
    fn ports_keep_their_data_in_the_install_on_every_computer() {
        let root = tmp("port-portable");
        let install = root.join("ports/n64/zelda");
        std::fs::create_dir_all(&install).unwrap();
        let program = install.join("Zelda64Recompiled");
        // N64 recomps: portable.txt beside the program, on Linux too, and their config there.
        let m = catalog::tests::profile("zelda64recomp");
        assert!(configure(&port_launch(&m, &root, &program, &install)).unwrap().is_empty());
        assert!(install.join("portable.txt").is_file());
        assert!(install.join("graphics.json").is_file());
        // HarbourMasters: told by SHIP_HOME.
        let m = catalog::tests::profile("ghostship");
        let env = configure(&port_launch(&m, &root, &program, &install)).unwrap();
        assert_eq!(env, vec![("SHIP_HOME".to_string(), install.to_string_lossy().into_owned())]);
        // Emulators keep Windows-only portable markers.
        let m = duckstation();
        let emu = root.join("emulators/duckstation");
        std::fs::create_dir_all(&emu).unwrap();
        configure(&port_launch(&m, &root, &emu.join("duckstation"), &emu)).unwrap();
        assert!(!emu.join("portable.txt").exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn old_data_is_copied_in_once_without_replacing_anything() {
        let root = tmp("adopt");
        let (old, new) = (root.join("appdata/Zelda64Recompiled"), root.join("port"));
        std::fs::create_dir_all(old.join("saves")).unwrap();
        std::fs::write(old.join("saves/file.bin"), b"old save").unwrap();
        std::fs::write(old.join("graphics.json"), b"old").unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("graphics.json"), b"new").unwrap();
        let mut values = Values::default();
        values.set("local_app_data", &root.join("appdata")).set("program_dir", &new);
        let list = [catalog::Adopt { from: "{local_app_data}/Zelda64Recompiled".into(), to: "{program_dir}".into() }];
        adopt(&list, &values);
        assert_eq!(std::fs::read(new.join("saves/file.bin")).unwrap(), b"old save");
        assert_eq!(std::fs::read(new.join("graphics.json")).unwrap(), b"new", "files already there win");
        assert_eq!(std::fs::read(old.join("graphics.json")).unwrap(), b"old", "the original stays");
        // Once only: later files in the old place are the player's own business.
        std::fs::write(old.join("later.bin"), b"x").unwrap();
        adopt(&list, &values);
        assert!(!new.join("later.bin").exists());
        // A borealis program's data folder (Dusklight), wherever it is: a portable one beside
        // the program is that folder itself.
        std::fs::write(new.join("data_location.json"), r#"{"version":1,"mode":"portable"}"#).unwrap();
        let dusk = [catalog::Adopt { from: "{borealis_data:TwilitRealm/Dusklight}".into(), to: "{program_dir}/data".into() }];
        adopt(&dusk, &values);
        assert!(!new.join("data/.romora-adopted").exists(), "nothing to copy into itself");
        let mut m = duckstation();
        m.setup.as_mut().unwrap().adopt.insert("*".into(), dusk.to_vec());
        assert!(validate(&m).is_ok());
        // A folder the system lacks is skipped.
        adopt(&[catalog::Adopt { from: "{app_data}/X".into(), to: "{program_dir}".into() }], &values);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn windows_style_setup_writes_portable_config_next_to_the_program() {
        let root = tmp("win");
        let m = duckstation();
        let install = root.join("emulators/duckstation/app");
        std::fs::create_dir_all(&install).unwrap();
        let program = install.join("duckstation-qt-x64-ReleaseLTCG.exe");
        let saves = root.join("saves/psx/Crash");
        let rom = root.join("roms/psx/Crash.chd");
        let bios = root.join("bios").join("psx");
        let l = Launch {
            manifest: &m,
            app_version: "",
            platform: "windows-x86_64",
            system: "psx",
            program: &program,
            install: &install,
            rom: &rom,
            saves: &saves,
            emulators: &root.join("emulators"),
            bios_dir: &bios,
            achievements: None,
            window: WindowMode::Fullscreen,
        };
        let env = configure(&l).unwrap();
        assert!(env.is_empty());
        assert!(install.join("portable.txt").is_file());
        let ini = std::fs::read_to_string(install.join("settings.ini")).unwrap();
        assert_eq!(ini::get(&ini, Some("BIOS"), "SearchDirectory").as_deref(), Some(&*bios.to_string_lossy()));
        assert_eq!(ini::get(&ini, Some("MemoryCards"), "Directory").as_deref(), Some(&*saves.to_string_lossy()));
        assert_eq!(ini::get(&ini, Some("Main"), "SetupWizardIncomplete").as_deref(), Some("false"));
        assert_eq!(ini::get(&ini, Some("Pad1"), "Cross").as_deref(), Some("SDL-0/A"));
        assert!(bios.is_dir() && saves.is_dir());

        // A missing BIOS is reported with the folder to put it in; a file there fixes it.
        let err = check_bios(&m, "psx", &bios, false).unwrap_err();
        assert!(!err.sign_in);
        assert_eq!(err.folder, bios.to_string_lossy());
        assert_eq!(err.missing[0].name, "a PlayStation BIOS");
        assert!(err.message.starts_with("DuckStation needs"), "{}", err.message);
        assert!(check_bios(&m, "psx", &bios, true).unwrap_err().message.contains("Sign in to RomM again"));
        std::fs::write(bios.join("SCPH5501.BIN"), b"x").unwrap();
        assert!(check_bios(&m, "psx", &bios, false).is_ok());
        assert!(uses_bios(&m, "psx") && !uses_bios(&m, "ps2"));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn linux_setup_uses_its_own_config_folders() {
        let root = tmp("linux");
        let m = duckstation();
        let install = root.join("emulators/duckstation");
        let program = install.join("DuckStation-x64.AppImage");
        let l = Launch {
            manifest: &m,
            app_version: "",
            platform: "linux-x86_64",
            system: "psx",
            program: &program,
            install: &install,
            rom: &root.join("roms/psx/Crash.chd"),
            saves: &root.join("saves/psx/Crash"),
            emulators: &root.join("emulators"),
            bios_dir: &root.join("bios/psx"),
            achievements: None,
            window: WindowMode::Fullscreen,
        };
        // What older Romora kept in `<emulators>/.profiles/<id>/` comes along, and stays there too.
        let legacy = root.join("emulators/.profiles").join(&m.id).join("config/duckstation");
        std::fs::create_dir_all(legacy.join("memcards")).unwrap();
        std::fs::write(legacy.join("memcards/Crash.mcd"), b"save").unwrap();
        let env = configure(&l).unwrap();
        let s = |p: PathBuf| p.to_string_lossy().into_owned();
        assert_eq!(
            env,
            [
                ("XDG_CONFIG_HOME".to_string(), s(install.join("config"))),
                ("XDG_DATA_HOME".to_string(), s(install.join("data"))),
                ("XDG_CACHE_HOME".to_string(), s(install.join("cache"))),
            ]
        );
        assert!(install.join("config/duckstation/settings.ini").is_file());
        assert_eq!(std::fs::read(install.join("config/duckstation/memcards/Crash.mcd")).unwrap(), b"save");
        assert!(legacy.join("memcards/Crash.mcd").is_file());
        assert!(!install.join("portable.txt").exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn mac_setup_gives_the_emulator_its_own_home() {
        let root = tmp("mac");
        let m = duckstation();
        let install = root.join("emulators/duckstation");
        let program = install.join("DuckStation.app/Contents/MacOS/DuckStation");
        let l = Launch {
            manifest: &m,
            app_version: "",
            platform: "macos-aarch64",
            system: "psx",
            program: &program,
            install: &install,
            rom: &root.join("roms/psx/Crash.chd"),
            saves: &root.join("saves/psx/Crash"),
            emulators: &root.join("emulators"),
            bios_dir: &root.join("bios/psx"),
            achievements: None,
            window: WindowMode::Fullscreen,
        };
        let env = configure(&l).unwrap();
        let home = install.join("home");
        assert_eq!(env, [("HOME".to_string(), home.to_string_lossy().into_owned())]);
        assert!(home.join("Library/Application Support/DuckStation/settings.ini").is_file());
        // Nothing is written inside the signed app bundle.
        assert!(!install.join("DuckStation.app").exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn signed_in_players_are_signed_in_to_emulators() {
        let root = tmp("ra");
        let login = achievements::Login { user: "player".into(), token: "abcdefghijklmnop".into(), login_time: 1700000000 };
        let launch = |id: &str, install: &Path| {
            let m = catalog::tests::profile(id);
            let program = install.join("emu.exe");
            std::fs::create_dir_all(install).unwrap();
            (m, program)
        };

        // DuckStation, portable: sealed token in [Cheevos].
        let install = root.join("emulators/duckstation");
        let (m, program) = launch("duckstation", &install);
        let l = Launch {
            manifest: &m,
            app_version: "",
            platform: "windows-x86_64",
            system: "psx",
            program: &program,
            install: &install,
            rom: &root.join("r.chd"),
            saves: &root.join("s"),
            emulators: &root.join("emulators"),
            bios_dir: &root.join("bios"),
            achievements: Some(&login),
            window: WindowMode::Fullscreen,
        };
        configure(&l).unwrap();
        let ini = std::fs::read_to_string(install.join("settings.ini")).unwrap();
        assert_eq!(ini::get(&ini, Some("Cheevos"), "Enabled").as_deref(), Some("true"));
        assert_eq!(ini::get(&ini, Some("Cheevos"), "Username").as_deref(), Some("player"));
        assert_eq!(ini::get(&ini, Some("Cheevos"), "Token").as_deref(), Some("SGscJDz7RypZ9aN5ohmzog=="));
        assert_eq!(ini::get(&ini, Some("Cheevos"), "LoginTimestamp").as_deref(), Some("1700000000"));

        // PPSSPP: user name in the ini, token in its own file beside it.
        let install = root.join("emulators/ppsspp");
        let (m, program) = launch("ppsspp", &install);
        let l = Launch { manifest: &m, system: "psp", program: &program, install: &install, ..l };
        configure(&l).unwrap();
        let system = install.join("memstick/PSP/SYSTEM");
        let ini = std::fs::read_to_string(system.join("ppsspp.ini")).unwrap();
        assert_eq!(ini::get(&ini, Some("Achievements"), "AchievementsUserName").as_deref(), Some("player"));
        assert_eq!(std::fs::read_to_string(system.join("ppsspp_retroachievements.dat")).unwrap(), "abcdefghijklmnop");

        // Signed out: nothing about achievements is written.
        let install = root.join("emulators/pcsx2");
        let (m, program) = launch("pcsx2", &install);
        let l = Launch { manifest: &m, system: "ps2", program: &program, install: &install, achievements: None, ..l };
        configure(&l).unwrap();
        let ini = std::fs::read_to_string(install.join("inis/PCSX2.ini")).unwrap();
        assert_eq!(ini::get(&ini, Some("Achievements"), "Username"), None);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn rejects_achievement_placeholders_outside_their_table() {
        let mut m = duckstation();
        m.setup.as_mut().unwrap().always.insert("x".into(), toml::Value::String("{ra.token}".into()));
        assert!(validate(&m).unwrap_err().contains("{ra.token}"));
        let mut m = duckstation();
        m.setup.as_mut().unwrap().achievements.as_mut().unwrap().token_file = Some("/abs/file".into());
        assert!(validate(&m).is_err());
    }

    #[test]
    fn switching_games_updates_save_paths_and_keeps_player_settings() {
        for (id, system, section, key) in [
            ("mgba", "gba", "ports.qt", "savegamePath"),
            ("duckstation", "psx", "MemoryCards", "Directory"),
            ("pcsx2", "ps2", "Folders", "MemoryCards"),
        ] {
            for platform in ["windows-x86_64", "linux-x86_64"] {
                let root = tmp(&format!("switch-{id}-{platform}"));
                let m = &catalog::tests::profile(id);
                let install = root.join("emulators with spaces").join(id);
                std::fs::create_dir_all(&install).unwrap();
                let program = install.join("emulator.exe");
                let saves = root.join("saves/Game One");
                let rom = root.join("roms/Game One.rom");
                let emulators = root.join("emulators with spaces");
                let bios = root.join("bios");
                let l = Launch {
                    manifest: m, platform, system, program: &program, install: &install,
                    app_version: "",
                    rom: &rom, saves: &saves, emulators: &emulators, bios_dir: &bios, achievements: None,
                    window: WindowMode::Fullscreen,
                };
                configure(&l).unwrap();
                let template = &m.setup.as_ref().unwrap().config[platform];
                let config = PathBuf::from(l.values().fill(template).unwrap());
                let mut text = std::fs::read_to_string(&config).unwrap();
                assert_eq!(ini::get(&text, Some(section), key).as_deref(), Some(&*saves.to_string_lossy()));
                text.push_str("\n[PlayerCustom]\nKeepMe = chosen\n");
                std::fs::write(&config, text).unwrap();

                let other_saves = root.join("saves/Game Two");
                let other_rom = root.join("roms/Game Two.rom");
                configure(&Launch { saves: &other_saves, rom: &other_rom, ..l }).unwrap();
                let text = std::fs::read_to_string(&config).unwrap();
                assert_eq!(ini::get(&text, Some(section), key).as_deref(), Some(&*other_saves.to_string_lossy()));
                assert_eq!(ini::get(&text, Some("PlayerCustom"), "KeepMe").as_deref(), Some("chosen"));
                std::fs::remove_dir_all(root).ok();
            }
        }
    }

    #[test]
    fn platforms_without_a_config_are_left_alone() {
        let root = tmp("none");
        let m = duckstation();
        let l = Launch {
            manifest: &m,
            app_version: "",
            platform: "android",
            system: "psx",
            program: &root.join("x"),
            install: &root,
            rom: &root.join("r.chd"),
            saves: &root.join("s"),
            emulators: &root,
            bios_dir: &root.join("b"),
            achievements: None,
            window: WindowMode::Fullscreen,
        };
        assert!(configure(&l).unwrap().is_empty());
        assert!(!root.join("s").exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn ports_get_only_their_window_key_and_only_in_files_they_made() {
        let root = tmp("port-window");
        let m = catalog::tests::profile("shipwright");
        let install = root.join("soh");
        std::fs::create_dir_all(&install).unwrap();
        let program = install.join("soh.exe");
        let (rom, saves, bios) = (root.join("oot.z64"), root.join("saves"), root.join("bios"));
        let launch = |window| Launch {
            manifest: &m,
            app_version: "",
            platform: "windows-x86_64",
            system: "n64",
            program: &program,
            install: &install,
            rom: &rom,
            saves: &saves,
            emulators: &root,
            bios_dir: &bios,
            achievements: None,
            window,
        };
        let file = install.join("shipofharkinian.json");
        configure(&launch(WindowMode::Windowed)).unwrap();
        assert!(!file.exists(), "a file the port has not made yet is left alone");

        std::fs::write(&file, r#"{"ConfigVersion": 3, "Window": {"Fullscreen": {"Enabled": true, "Width": 2560}}}"#).unwrap();
        configure(&launch(WindowMode::Windowed)).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(doc["Window"]["Fullscreen"], serde_json::json!({"Enabled": false, "Width": 2560}));
        assert_eq!(doc["ConfigVersion"], 3);
        configure(&launch(WindowMode::Borderless)).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(doc["Window"]["Fullscreen"]["Enabled"], true);
        assert_eq!(doc["CVars"]["gSettings"]["SdlWindowedFullscreen"], 1);

        // A file the port broke does not stop the game; it is not touched either.
        std::fs::write(&file, "{oops").unwrap();
        configure(&launch(WindowMode::Fullscreen)).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{oops");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn launch_arguments_can_point_at_a_bios() {
        let root = tmp("args");
        let m = catalog::tests::profile("ares");
        let build = m.build_for("windows-x86_64").unwrap();
        let templates = crate::launcher::arg_templates(build, m.kind, WindowMode::Fullscreen);
        assert_eq!(templates[0], "--fullscreen");
        let program = root.join("ares/ares.exe");
        let launch = |system: &'static str, bios: PathBuf| {
            let (m, program, root) = (&m, &program, &root);
            move |f: &dyn Fn(&Launch) -> Vec<String>| {
                f(&Launch {
                    manifest: m,
                    app_version: "",
                    platform: "windows-x86_64",
                    system,
                    program,
                    install: root,
                    rom: &root.join("Wario Land 4 {beta}.gba"),
                    saves: root,
                    emulators: root,
                    bios_dir: &bios,
                    achievements: None,
                    window: WindowMode::Fullscreen,
                })
            }
        };
        let gba = root.join("bios").join("gba");
        let args = launch("gba", gba.clone())(&|l| fill_args(l, &templates).unwrap());
        assert_eq!(args[2], format!("GameBoyAdvance/Firmware/BIOS.World={}", gba.join("gba_bios.bin").display()));
        assert_eq!(args[3], root.join("Wario Land 4 {beta}.gba").to_string_lossy());
        // Another console's game still gets the GBA BIOS's own folder.
        let args = launch("n64", root.join("bios").join("n64"))(&|l| fill_args(l, &templates).unwrap());
        assert_eq!(args[2], format!("GameBoyAdvance/Firmware/BIOS.World={}", gba.join("gba_bios.bin").display()));

        let mut bad = m.clone();
        bad.builds[0].args = Some(vec!["{bois}".into()]);
        assert!(validate(&bad).unwrap_err().contains("{bois}"));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn copies_keys_where_the_emulator_wants_them() {
        let root = tmp("place");
        let m = catalog::tests::profile("cemu");
        let install = root.join("emulators/cemu/app");
        std::fs::create_dir_all(&install).unwrap();
        let bios = root.join("bios/wiiu");
        std::fs::create_dir_all(&bios).unwrap();
        std::fs::write(bios.join("keys.txt"), b"abc").unwrap();
        let program = install.join("Cemu.exe");
        let l = Launch {
            manifest: &m,
            app_version: "",
            platform: "windows-x86_64",
            system: "wiiu",
            program: &program,
            install: &install,
            rom: &root.join("roms/wiiu/Game.wua"),
            saves: &root.join("saves/wiiu/Game"),
            emulators: &root.join("emulators"),
            bios_dir: &bios,
            achievements: None,
            window: WindowMode::Fullscreen,
        };
        assert!(configure(&l).unwrap().is_empty());
        // The portable folder turns on Cemu's portable mode; keys.txt goes inside it.
        assert_eq!(std::fs::read(install.join("portable/keys.txt")).unwrap(), b"abc");

        let linux = Launch { platform: "linux-x86_64", ..l };
        let env = configure(&linux).unwrap();
        let data = install.join("data");
        assert_eq!(env[1], ("XDG_DATA_HOME".to_string(), data.to_string_lossy().into_owned()));
        assert_eq!(std::fs::read(data.join("Cemu/keys.txt")).unwrap(), b"abc");
        std::fs::remove_dir_all(root).ok();
    }
}
