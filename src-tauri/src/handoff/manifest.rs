//! `handoff.json` itself: its fields (draft 0.1, `"handoff": 1`), the checks Romora makes
//! before trusting any of it, and the argument lists it describes. Pure, so every rule is
//! covered by unit tests. Spec: https://github.com/ensapra/handoff/blob/main/SPEC.md

use std::collections::BTreeMap;
use std::path::{Component, Path};

use serde::Deserialize;

use crate::settings::WindowMode;

/// The largest `handoff.json` Romora reads (SPEC §1).
pub const MAX_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Port,
    Emulator,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Program {
    pub windows: Option<String>,
    pub linux: Option<String>,
    pub macos: Option<String>,
    pub android: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Launch {
    pub program: Program,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub rom_args: Vec<String>,
    #[serde(default)]
    pub options: BTreeMap<String, Vec<String>>,
    #[cfg(not(target_os = "android"))]
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Android: the game sends the launcher's `handoff_closed` notice when it closes.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    #[serde(default)]
    pub close_notice: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileType {
    Game,
    Bios,
    Firmware,
    Key,
    Other,
}

/// One file the player brings (SPEC §3 `files`).
#[derive(Debug, Clone, Deserialize)]
pub struct File {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: FileType,
    pub label: String,
    pub system: Option<String>,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub sha256: Vec<String>,
    #[serde(default)]
    pub optional: bool,
    pub import: Vec<String>,
}

impl File {
    /// Whether `path` has one of the accepted extensions (any, when none are listed).
    pub fn accepts(&self, path: &Path) -> bool {
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        self.extensions.is_empty() || self.extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext))
    }

    /// Whether a file with this SHA-256 (lowercase hex) may be used.
    pub fn hash_allowed(&self, sha256: &str) -> bool {
        self.sha256.is_empty() || self.sha256.iter().any(|h| h.eq_ignore_ascii_case(sha256))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Saves {
    pub export: Vec<String>,
    pub import: Vec<String>,
    pub info: Option<Vec<String>>,
    #[serde(default)]
    pub same_on_all: bool,
    #[serde(default)]
    pub per_game: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Game {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub files: Vec<String>,
}

/// A parsed, checked `handoff.json`. Unknown fields are ignored (SPEC §8).
#[derive(Debug, Clone, Deserialize)]
pub struct Handoff {
    pub handoff: u32,
    pub name: String,
    pub kind: Kind,
    pub launch: Launch,
    #[serde(default)]
    pub files: Vec<File>,
    pub saves: Option<Saves>,
    #[serde(default)]
    pub games: Vec<Game>,
    pub ready: Option<Vec<String>>,
}

/// Which `launch.program` entry this device uses.
pub fn os_key() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn plain_relative(value: &str) -> bool {
    let path = Path::new(value);
    !value.is_empty()
        && !value.contains('\\')
        && path.components().all(|c| matches!(c, Component::Normal(_)))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Handoff {
    /// Reads and checks a `handoff.json`. Anything Romora would have to trust blindly (a
    /// program outside the build, a command without its `{file}`) makes the whole file unusable.
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > MAX_BYTES {
            return Err("handoff.json is larger than 256 KiB".into());
        }
        let h: Handoff = serde_json::from_str(text).map_err(|e| format!("handoff.json is not valid: {e}"))?;
        h.check()?;
        Ok(h)
    }

    fn check(&self) -> Result<(), String> {
        if self.handoff != 1 {
            return Err(format!("handoff.json version {} is not supported", self.handoff));
        }
        if self.name.trim().is_empty() {
            return Err("handoff.json has no name".into());
        }
        let p = &self.launch.program;
        for desktop in [&p.windows, &p.linux, &p.macos].into_iter().flatten() {
            if !plain_relative(desktop) {
                return Err(format!("handoff.json program {desktop:?} is not a path inside the build"));
            }
        }
        if let Some(package) = &p.android {
            let ok = package.split('.').count() >= 2
                && package.split('.').all(|part| part.starts_with(|c: char| c.is_ascii_alphabetic()) && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
            if !ok {
                return Err(format!("handoff.json Android package {package:?} is not valid"));
            }
        }
        let mut ids = std::collections::BTreeSet::new();
        for f in &self.files {
            if !valid_id(&f.id) || !ids.insert(f.id.as_str()) {
                return Err(format!("handoff.json file id {:?} is not valid or repeats", f.id));
            }
            needs_file(&f.import, "files[].import")?;
        }
        if let Some(s) = &self.saves {
            needs_file(&s.export, "saves.export")?;
            needs_file(&s.import, "saves.import")?;
        }
        if self.kind == Kind::Emulator && !self.launch.rom_args.is_empty() && !self.launch.rom_args.iter().any(|a| a.contains("{rom}")) {
            return Err("handoff.json rom_args has no {rom}".into());
        }
        for g in &self.games {
            if !valid_id(&g.id) {
                return Err(format!("handoff.json game id {:?} is not valid", g.id));
            }
        }
        Ok(())
    }

    /// The program (desktop: a path inside the build; Android: the package) for this device.
    pub fn program(&self) -> Option<&str> {
        let p = &self.launch.program;
        match os_key() {
            "android" => p.android.as_deref(),
            "windows" => p.windows.as_deref(),
            "macos" => p.macos.as_deref(),
            _ => p.linux.as_deref(),
        }
    }

    /// Whether its saves can be kept per game: a port's saves are its game's, an emulator's
    /// only when its commands take `{rom}` (`per_game`).
    pub fn saves_per_game(&self) -> Option<&Saves> {
        self.saves.as_ref().filter(|s| self.kind == Kind::Port || s.per_game)
    }

    /// The `games` entry for a title, when this release holds several games.
    pub fn game_for(&self, title: &str) -> Option<&Game> {
        fn norm(s: &str) -> String {
            s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
        }
        let title = norm(title);
        self.games.iter().find(|g| norm(&g.name) == title).or(self.games.first())
    }

    /// The `files` entries a game needs: all of them, less those another `games` entry claims.
    pub fn files_for(&self, game: Option<&Game>) -> Vec<&File> {
        let claimed: std::collections::BTreeSet<&str> = self.games.iter().flat_map(|g| g.files.iter().map(String::as_str)).collect();
        self.files
            .iter()
            .filter(|f| !claimed.contains(f.id.as_str()) || game.is_some_and(|g| g.files.contains(&f.id)))
            .collect()
    }

    /// The window option the player chose, as the game's own arguments. Borderless falls back
    /// to fullscreen, as everywhere in Romora.
    pub fn window_args(&self, mode: WindowMode) -> &[String] {
        let o = &self.launch.options;
        let pick = match mode {
            WindowMode::Fullscreen => o.get("fullscreen"),
            WindowMode::Borderless => o.get("borderless").or(o.get("fullscreen")),
            WindowMode::Windowed => o.get("windowed"),
        };
        pick.map(Vec::as_slice).unwrap_or_default()
    }

    /// Start arguments, unfilled: `launch.args`, the game's `args`, `rom_args` when a game file
    /// is opened, then the chosen options (SPEC §3 `launch`).
    pub fn start_args(&self, game: Option<&Game>, with_rom: bool, mode: WindowMode, language: Option<&str>) -> Vec<String> {
        let mut args = self.launch.args.clone();
        args.extend(game.iter().flat_map(|g| g.args.iter().cloned()));
        if with_rom {
            if self.launch.rom_args.is_empty() {
                args.push("{rom}".into());
            } else {
                args.extend(self.launch.rom_args.iter().cloned());
            }
        }
        args.extend(self.window_args(mode).iter().cloned());
        if let (Some(lang), Some(opt)) = (language, self.launch.options.get("language")) {
            args.extend(opt.iter().map(|a| a.replace("{value}", lang)));
        }
        args
    }

    /// `launch.env` without anything that could change how the program itself is loaded.
    #[cfg(not(target_os = "android"))]
    pub fn env(&self) -> Vec<(String, String)> {
        const BLOCKED: &[&str] = &["PATH", "HOME", "USERPROFILE", "TEMP", "TMP", "TMPDIR", "LD_PRELOAD", "LD_LIBRARY_PATH", "DYLD_INSERT_LIBRARIES", "DYLD_LIBRARY_PATH", "HANDOFF"];
        self.launch
            .env
            .iter()
            .filter(|(k, _)| {
                let ok = !k.is_empty() && k.len() <= 64 && !k.starts_with(|c: char| c.is_ascii_digit()) && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                ok && !BLOCKED.contains(&k.to_ascii_uppercase().as_str())
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}

fn needs_file(command: &[String], what: &str) -> Result<(), String> {
    if command.iter().any(|a| a.contains("{file}")) {
        Ok(())
    } else {
        Err(format!("handoff.json {what} has no {{file}}"))
    }
}

/// Values for a command's or launch's placeholders (SPEC §4). On Android, `{rom}` and
/// `{file}` are `-`: the files travel as `content://` links instead.
#[derive(Debug, Clone, Default)]
pub struct Values<'a> {
    pub rom: Option<&'a str>,
    pub file: Option<&'a str>,
    pub game: Option<&'a str>,
}

/// Fills the placeholders in an argument list. A placeholder with no value is an error, so a
/// command never runs with `{rom}` taken literally.
pub fn fill(args: &[String], v: &Values) -> Result<Vec<String>, String> {
    args.iter()
        .map(|a| {
            let mut out = a.clone();
            for (key, value) in [("{rom}", v.rom), ("{file}", v.file), ("{game}", v.game)] {
                if out.contains(key) {
                    out = out.replace(key, value.ok_or_else(|| format!("handoff.json uses {key} where Romora has none"))?);
                }
            }
            Ok(out)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORT: &str = r#"{
      "handoff": 1, "name": "Dusklight", "kind": "port", "systems": ["gamecube"],
      "launch": {
        "program": { "windows": "Dusklight.exe", "linux": "Dusklight", "macos": "Dusklight.app", "android": "com.example.dusklight" },
        "args": ["--handoff"],
        "options": { "fullscreen": ["--fullscreen"], "windowed": ["--windowed"], "language": ["--lang", "{value}"] },
        "env": { "GAME_MODE": "1", "LD_PRELOAD": "evil.so", "PATH": "x" },
        "close_notice": true
      },
      "files": [ { "id": "game", "type": "game", "label": "Your copy", "extensions": ["iso", "RVZ"],
                   "sha256": ["AA00000000000000000000000000000000000000000000000000000000000000"], "import": ["--import-game", "{file}"] } ],
      "saves": { "export": ["--export-saves", "{file}"], "import": ["--import-saves", "{file}"], "info": ["--saves-info"], "same_on_all": true },
      "ready": ["--ready"],
      "future_field": { "ignored": true }
    }"#;

    #[test]
    fn reads_the_spec_example_and_ignores_unknown_fields() {
        let h = Handoff::parse(PORT).unwrap();
        assert_eq!(h.kind, Kind::Port);
        assert_eq!(h.files[0].kind, FileType::Game);
        assert!(h.saves.as_ref().unwrap().same_on_all);
        assert!(h.saves_per_game().is_some());
        assert!(h.launch.close_notice);
    }

    #[test]
    fn start_args_follow_the_spec_order_and_the_window_setting() {
        let h = Handoff::parse(PORT).unwrap();
        assert_eq!(h.start_args(None, false, WindowMode::Windowed, Some("pt-BR")), ["--handoff", "--windowed", "--lang", "pt-BR"]);
        // Borderless without its own switch uses fullscreen's.
        assert_eq!(h.start_args(None, false, WindowMode::Borderless, None), ["--handoff", "--fullscreen"]);
    }

    #[test]
    fn emulators_open_the_game_with_rom_args_or_the_file_alone() {
        let mut h = Handoff::parse(PORT).unwrap();
        h.kind = Kind::Emulator;
        h.launch.args.clear();
        h.launch.options.clear();
        assert_eq!(h.start_args(None, true, WindowMode::Fullscreen, None), ["{rom}"]);
        h.launch.rom_args = vec!["-e".into(), "{rom}".into()];
        let filled = fill(&h.start_args(None, true, WindowMode::Fullscreen, None), &Values { rom: Some("/g/Game.gba"), ..Default::default() }).unwrap();
        assert_eq!(filled, ["-e", "/g/Game.gba"]);
        // An emulator's saves are a game's only with per_game.
        assert!(h.saves_per_game().is_none());
    }

    #[test]
    fn programs_outside_the_build_and_commands_without_a_file_are_refused() {
        for bad in [r#""../evil.exe""#, r#""/usr/bin/sh""#, r#""C:\\evil.exe""#, r#""""#] {
            let text = PORT.replace(r#""Dusklight.exe""#, bad);
            assert!(Handoff::parse(&text).is_err(), "{bad} was accepted");
        }
        let text = PORT.replace(r#"["--export-saves", "{file}"]"#, r#"["--export-saves"]"#);
        assert!(Handoff::parse(&text).unwrap_err().contains("saves.export"));
        assert!(Handoff::parse(&PORT.replace(r#""handoff": 1"#, r#""handoff": 2"#)).is_err());
    }

    #[test]
    fn env_drops_loader_variables() {
        let h = Handoff::parse(PORT).unwrap();
        assert_eq!(h.env(), [("GAME_MODE".to_string(), "1".to_string())]);
    }

    #[test]
    fn files_check_extension_and_hash() {
        let h = Handoff::parse(PORT).unwrap();
        let f = &h.files[0];
        assert!(f.accepts(Path::new("/x/Game.rvz")));
        assert!(!f.accepts(Path::new("/x/Game.zip")));
        assert!(f.hash_allowed(&format!("aa{}", "0".repeat(62))));
        assert!(!f.hash_allowed(&"b".repeat(64)));
    }

    #[test]
    fn games_claim_their_own_files() {
        let text = r#"{ "handoff": 1, "name": "Pair", "kind": "port", "launch": { "program": { "linux": "pair" } },
          "files": [
            { "id": "rom-blue", "type": "game", "label": "Blue", "import": ["--rom", "{file}"] },
            { "id": "rom-red", "type": "game", "label": "Red", "import": ["--rom", "{file}"] },
            { "id": "bios", "type": "bios", "label": "BIOS", "import": ["--bios", "{file}"] } ],
          "games": [ { "id": "blue", "name": "Pokémon Blue", "args": ["--game=blue"], "files": ["rom-blue"] },
                     { "id": "red", "name": "Pokémon Red", "args": ["--game=red"], "files": ["rom-red"] } ] }"#;
        let h = Handoff::parse(text).unwrap();
        let red = h.game_for("Pokémon Red");
        assert_eq!(red.unwrap().id, "red");
        let ids: Vec<_> = h.files_for(red).iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, ["rom-red", "bios"]);
        assert_eq!(h.start_args(red, false, WindowMode::Windowed, None), ["--game=red"]);
    }

    #[test]
    fn missing_placeholder_values_are_errors() {
        assert!(fill(&["{rom}".into()], &Values::default()).is_err());
        assert_eq!(fill(&["--x".into(), "{file}".into()], &Values { file: Some("-"), ..Default::default() }).unwrap(), ["--x", "-"]);
    }
}
