//! Emulator auto-setup: before a game starts, Romora makes sure the emulator has the BIOS
//! files it needs and writes the settings from its catalog entry into the emulator's own
//! config file, so the game opens fullscreen, finds its BIOS, saves where sync can see them
//! and takes a controller without the player opening the emulator's menus.
//!
//! Everything an emulator needs is data in its `catalog/emulators/<id>.toml` (`[setup]` and
//! `[[bios]]`), so supporting another emulator is a catalog change, not a code change.
//!
//! - `values`: the `{placeholders}` and what they stand for
//! - `ini`, `config`: editing config files in place
//! - `bios`: checking for BIOS files; `firmware`: getting them from RomM
//! - `achievements`: the player's RetroAchievements sign-in, for emulators that support it

pub mod achievements;
mod bios;
mod config;
pub mod firmware;
mod ini;
mod values;

use std::path::{Path, PathBuf};

use crate::catalog::{Manifest, Setup};

pub use values::Values;

/// Folder under the emulators folder holding one BIOS folder per console.
pub const BIOS_DIR: &str = "bios";
/// Folder under the emulators folder holding Linux emulators' own config and data, kept
/// apart from the install so updates do not wipe the player's settings.
const PROFILES_DIR: &str = ".profiles";

/// Checks the `[setup]` and `[[bios]]` parts of a manifest when the catalog is read.
pub fn validate(m: &Manifest) -> Result<(), String> {
    let ids: Vec<&str> = m.bios.iter().filter_map(|b| b.id.as_deref()).collect();
    for b in &m.bios {
        if b.files.is_empty() {
            return Err(format!("[[bios]] {} lists no files", b.name));
        }
    }
    let Some(setup) = &m.setup else { return Ok(()) };
    let check_with = |text: &str, ra: bool| -> Result<(), String> {
        let known = |n: &str| values::is_known(n, &ids) || (ra && values::RA.contains(&n));
        match values::names(text).into_iter().find(|n| !known(n)) {
            Some(bad) => Err(format!("unknown placeholder `{{{bad}}}` in `{text}`")),
            None => Ok(()),
        }
    };
    let check = |text: &str| check_with(text, false);
    for path in setup.config.values() {
        check(path)?;
        if !path.starts_with('{') {
            return Err(format!("config path `{path}` must start with a folder placeholder such as {{program_dir}}"));
        }
        if path.contains("{config_dir}") {
            return Err(format!("config path `{path}` cannot use {{config_dir}}"));
        }
    }
    for p in &setup.portable {
        if p.is_empty() || p.contains(['/', '\\']) || p.contains("..") {
            return Err(format!("portable file `{p}` must be a plain file name"));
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
    all.into_iter().try_for_each(check)?;
    if let Some(ra) = &setup.achievements {
        let mut all = Vec::new();
        strings(&ra.values, &mut all);
        all.into_iter().try_for_each(|t| check_with(t, true))?;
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
    /// The player's emulators folder.
    pub emulators: &'a Path,
    /// The player's RetroAchievements sign-in, when they have one.
    pub achievements: Option<&'a achievements::Login>,
}

impl Launch<'_> {
    /// BIOS folder for the game's console.
    pub fn bios_dir(&self) -> PathBuf {
        bios_dir(self.emulators, self.system)
    }

    fn profile(&self) -> PathBuf {
        self.emulators.join(PROFILES_DIR).join(&self.manifest.id)
    }

    fn values(&self) -> Values {
        let mut v = Values::default();
        let program_dir = self.program.parent().unwrap_or(self.install);
        let profile = self.profile();
        v.set("saves", self.saves)
            .set("bios", &self.bios_dir())
            .set("rom", self.rom)
            .set("rom_dir", self.rom.parent().unwrap_or(Path::new("")))
            .set("install", self.install)
            .set("program_dir", program_dir)
            .set("config_home", &profile.join("config"))
            .set("data_home", &profile.join("data"));
        for b in bios::for_system(&self.manifest.bios, self.system) {
            if let Some(id) = &b.id {
                let dir = self.bios_dir();
                let file = bios::find(b, &dir).unwrap_or_else(|| dir.join(&b.files[0]));
                v.set(&format!("bios.{id}"), &file);
            }
        }
        v
    }
}

/// BIOS folder for a console under an emulators folder.
pub fn bios_dir(emulators: &Path, system: &str) -> PathBuf {
    emulators.join(BIOS_DIR).join(crate::library::sanitize(system))
}

/// Why a game cannot start yet.
#[derive(Debug)]
pub enum Problem {
    /// Required BIOS files are missing; the player puts them in `folder`.
    MissingBios { message: String, folder: PathBuf },
}

/// Required BIOS entries for this launch that have no file yet.
pub fn missing_bios<'a>(l: &'a Launch) -> Vec<&'a crate::catalog::Bios> {
    bios::missing(&l.manifest.bios, l.system, &l.bios_dir())
}

/// The problem to report for files still missing after trying RomM.
pub fn bios_problem(l: &Launch, missing: &[&crate::catalog::Bios]) -> Problem {
    let folder = l.bios_dir();
    let _ = std::fs::create_dir_all(&folder);
    Problem::MissingBios { message: bios::message(&l.manifest.name, missing, &folder), folder }
}

/// Environment for the emulator process.
pub type Env = Vec<(String, String)>;

/// Writes the emulator's settings for this game. Returns the environment the emulator must
/// start with (Linux: its own config and data folders).
pub fn configure(l: &Launch) -> Result<Env, String> {
    let Some(setup) = &l.manifest.setup else { return Ok(Vec::new()) };
    let Some(path_template) = setup.config.get(l.platform) else { return Ok(Vec::new()) };
    let mut values = l.values();
    std::fs::create_dir_all(l.saves).map_err(|e| format!("Could not create the save folder: {e}"))?;
    std::fs::create_dir_all(l.bios_dir()).map_err(|e| format!("Could not create the BIOS folder: {e}"))?;
    let path = PathBuf::from(values.fill(path_template)?);
    if path_template.starts_with("{program_dir}") {
        let dir = l.program.parent().unwrap_or(l.install);
        for marker in &setup.portable {
            let file = dir.join(marker);
            if !file.exists() {
                std::fs::write(&file, b"").map_err(|e| format!("Could not turn on portable mode: {e}"))?;
            }
        }
    }
    values.set("config_dir", path.parent().unwrap_or(Path::new("")));
    let signed_in = match (&setup.achievements, l.achievements) {
        (Some(ra), Some(login)) => {
            let portable = path_template.starts_with("{program_dir}");
            achievements::add_values(&mut values, login, portable);
            achievements::entries(ra, &values)
        }
        _ => None,
    };
    write_settings(setup, &path, &values, signed_in.as_ref().map_or(&[][..], |(e, _)| e))?;
    if let Some((_, Some(file))) = &signed_in {
        achievements::write_token_file(file, l.achievements.map(|a| a.token.as_str()).unwrap_or_default())?;
    }

    let mut env = Vec::new();
    if path_template.contains("{config_home}") || path_template.contains("{data_home}") {
        for (var, name) in [("XDG_CONFIG_HOME", "config_home"), ("XDG_DATA_HOME", "data_home")] {
            let dir = values.fill(&format!("{{{name}}}"))?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {dir}: {e}"))?;
            env.push((var.to_string(), dir));
        }
    }
    Ok(env)
}

/// Applies a setup's values (and `extra` ones written every time) to the config file at
/// `path`, rewriting it only on change.
fn write_settings(setup: &Setup, path: &Path, values: &Values, extra: &[config::Entry]) -> Result<(), String> {
    let current = match std::fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Could not read {}: {e}", path.display())),
    };
    let mut always = config::entries(&setup.always, values)?;
    always.extend_from_slice(extra);
    let defaults = config::entries(&setup.defaults, values)?;
    let next = config::apply(setup.format, &current, &always, &defaults)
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
        catalog::bundled().into_iter().find(|m| m.id == "duckstation").unwrap()
    }

    #[test]
    fn bundled_entries_are_valid() {
        // `bundled()` panics on an invalid entry; also check setups exist where promised.
        let all = catalog::bundled();
        for id in ["duckstation", "pcsx2", "mgba", "ppsspp", "xemu"] {
            let m = all.iter().find(|m| m.id == id).unwrap();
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
        let l = Launch {
            manifest: &m,
            platform: "windows-x86_64",
            system: "psx",
            program: &program,
            install: &install,
            rom: &rom,
            saves: &saves,
            emulators: &root.join("emulators"),
            achievements: None,
        };
        let env = configure(&l).unwrap();
        assert!(env.is_empty());
        assert!(install.join("portable.txt").is_file());
        let ini = std::fs::read_to_string(install.join("settings.ini")).unwrap();
        let bios = root.join("emulators").join("bios").join("psx");
        assert_eq!(ini::get(&ini, Some("BIOS"), "SearchDirectory").as_deref(), Some(&*bios.to_string_lossy()));
        assert_eq!(ini::get(&ini, Some("MemoryCards"), "Directory").as_deref(), Some(&*saves.to_string_lossy()));
        assert_eq!(ini::get(&ini, Some("Main"), "SetupWizardIncomplete").as_deref(), Some("false"));
        assert_eq!(ini::get(&ini, Some("Pad1"), "Cross").as_deref(), Some("SDL-0/A"));
        assert!(bios.is_dir() && saves.is_dir());

        // A missing BIOS is reported with the folder to put it in; a file there fixes it.
        assert_eq!(missing_bios(&l).len(), 1);
        let Problem::MissingBios { folder, message } = bios_problem(&l, &missing_bios(&l));
        assert_eq!(folder, bios);
        assert!(message.starts_with("DuckStation needs"), "{message}");
        std::fs::write(bios.join("SCPH5501.BIN"), b"x").unwrap();
        assert!(missing_bios(&l).is_empty());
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
            platform: "linux-x86_64",
            system: "psx",
            program: &program,
            install: &install,
            rom: &root.join("roms/psx/Crash.chd"),
            saves: &root.join("saves/psx/Crash"),
            emulators: &root.join("emulators"),
            achievements: None,
        };
        let env = configure(&l).unwrap();
        let profile = root.join("emulators").join(".profiles").join("duckstation");
        assert_eq!(env[0], ("XDG_CONFIG_HOME".to_string(), profile.join("config").to_string_lossy().into_owned()));
        assert!(profile.join("config/duckstation/settings.ini").is_file());
        assert!(!install.join("portable.txt").exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn signed_in_players_are_signed_in_to_emulators() {
        let root = tmp("ra");
        let all = catalog::bundled();
        let login = achievements::Login { user: "player".into(), token: "abcdefghijklmnop".into(), login_time: 1700000000 };
        let launch = |id: &str, install: &Path| {
            let m = all.iter().find(|m| m.id == id).unwrap().clone();
            let program = install.join("emu.exe");
            std::fs::create_dir_all(install).unwrap();
            (m, program)
        };

        // DuckStation, portable: sealed token in [Cheevos].
        let install = root.join("emulators/duckstation");
        let (m, program) = launch("duckstation", &install);
        let l = Launch {
            manifest: &m,
            platform: "windows-x86_64",
            system: "psx",
            program: &program,
            install: &install,
            rom: &root.join("r.chd"),
            saves: &root.join("s"),
            emulators: &root.join("emulators"),
            achievements: Some(&login),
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
    fn platforms_without_a_config_are_left_alone() {
        let root = tmp("none");
        let m = duckstation();
        let l = Launch {
            manifest: &m,
            platform: "android",
            system: "psx",
            program: &root.join("x"),
            install: &root,
            rom: &root.join("r.chd"),
            saves: &root.join("s"),
            emulators: &root,
            achievements: None,
        };
        assert!(configure(&l).unwrap().is_empty());
        assert!(!root.join("s").exists());
        std::fs::remove_dir_all(root).ok();
    }
}
