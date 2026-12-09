//! Whether a way to play keeps its in-game saves where Romora syncs them, worked out from
//! its catalog entry. A catalog entry has to say how its saves sync, that its consoles have
//! no in-game saves, or why Romora can't sync them, so a player is always told rather than
//! losing saves silently (see `every_emulator_declares_its_saves`).

use serde::Serialize;

use crate::catalog::{Kind, Manifest};

/// How a way to play's saves are handled on one platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SaveSupport {
    /// Saves land in (or are copied to) the game's own save folder, which syncs with RomM.
    Synced,
    /// The consoles it plays have no in-game saves.
    NoSaves,
    /// Ports: decided by the setup profile (recomplauncher.json) of the installed release.
    FromProfile,
    /// Saves stay where the program keeps them; `reason` says why, for the player.
    NotSynced { reason: String },
}

impl SaveSupport {
    pub fn synced(&self) -> bool {
        matches!(self, SaveSupport::Synced | SaveSupport::NoSaves)
    }

    /// The note for the player when saves will not sync, if any.
    pub fn note(&self, name: &str) -> Option<String> {
        match self {
            SaveSupport::NotSynced { reason } => Some(format!("Saves from {name} are not synced with RomM: {reason}")),
            _ => None,
        }
    }
}

/// Whether any `[setup]` value written on `platform` points the program at `{saves}`.
fn setup_writes_saves(m: &Manifest, platform: &str) -> bool {
    let Some(setup) = &m.setup else { return false };
    if setup.config_for(platform).is_none() {
        return false;
    }
    fn mentions(v: &toml::Value) -> bool {
        match v {
            toml::Value::String(s) => s.contains("{saves}"),
            toml::Value::Table(t) => t.values().any(mentions),
            toml::Value::Array(a) => a.iter().any(mentions),
            _ => false,
        }
    }
    setup.always.values().any(mentions) || setup.defaults.values().any(mentions)
}

/// Whether the launch arguments on `platform` hand the program `{saves}`.
fn args_name_saves(m: &Manifest, platform: &str) -> bool {
    m.build_for(platform).and_then(|b| b.args.as_ref()).is_some_and(|args| args.iter().any(|a| a.contains("{saves}")))
}

/// Whether a `[[saves]]` entry tells Romora where the saves are on `platform`.
fn has_save_location(m: &Manifest, platform: &str) -> bool {
    crate::catalog::platform_ids(platform).chain(["*"]).any(|p| m.saves.iter().any(|l| l.platform == p))
}

/// How `m` handles saves on `platform`, from its catalog entry alone.
pub fn of(m: &Manifest, platform: &str) -> SaveSupport {
    if m.no_saves {
        return SaveSupport::NoSaves;
    }
    if platform == "android" {
        // Android apps keep saves in their own storage, which another app cannot read, unless
        // the entry puts them in shared storage (Romora's folder or the storage root, which
        // Romora reads with "All files access") for Android specifically.
        if m.saves.iter().any(|l| l.platform == "android" && l.reachable_on_android()) {
            return SaveSupport::Synced;
        }
        return SaveSupport::NotSynced {
            reason: m.saves_note.clone().unwrap_or_else(|| {
                "on Android it keeps saves in its own app storage, which Romora can't reach.".into()
            }),
        };
    }
    if setup_writes_saves(m, platform) || has_save_location(m, platform) || args_name_saves(m, platform) {
        return SaveSupport::Synced;
    }
    if let Some(reason) = &m.saves_note {
        return SaveSupport::NotSynced { reason: reason.clone() };
    }
    if m.kind == Kind::Port {
        return SaveSupport::FromProfile;
    }
    SaveSupport::NotSynced {
        reason: "Romora doesn't know where it keeps saves on this system yet, so they stay on this device.".into(),
    }
}

/// How `m` handles saves for a game of `system` on `platform`: as `of`, except that save
/// folders given only for other consoles don't count (Dolphin's Wii saves for a GameCube game).
pub fn for_game(m: &Manifest, platform: &str, system: &str) -> SaveSupport {
    let support = of(m, platform);
    if support != SaveSupport::Synced {
        return support;
    }
    let here: Vec<_> = m.saves.iter().filter(|l| crate::catalog::platform_ids(platform).chain(["*"]).any(|p| p == l.platform)).collect();
    if here.is_empty() || here.iter().any(|l| l.covers(system)) {
        return support;
    }
    if platform != "android" && (setup_writes_saves(m, platform) || args_name_saves(m, platform)) {
        return support;
    }
    SaveSupport::NotSynced {
        reason: m.saves_note.clone().unwrap_or_else(|| "Romora doesn't know where it keeps saves for this console yet, so they stay on this device.".into()),
    }
}

/// A port's support once its setup profile is known: whether it declares its saves.
pub fn for_port(m: &Manifest, platform: &str, profile_saves: Option<bool>) -> SaveSupport {
    match (of(m, platform), profile_saves) {
        (SaveSupport::FromProfile, Some(true)) => SaveSupport::Synced,
        (SaveSupport::FromProfile, Some(false)) => SaveSupport::NotSynced {
            reason: "its setup profile does not say where it keeps saves, so they stay on this device.".into(),
        },
        (SaveSupport::FromProfile, None) => SaveSupport::NotSynced {
            reason: "it has no setup profile that says where it keeps saves, so they stay on this device.".into(),
        },
        (other, _) => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(text: &str) -> Manifest {
        crate::catalog::tests::toml_entry(text)
    }

    const BASE: &str = r#"
        id = "emu"
        name = "Emu"
        kind = "emulator"
        systems = ["gba"]
        [source]
        github = "a/emu"
        [[builds]]
        platform = "windows-x86_64"
        asset = '\.zip$'
        [[builds]]
        platform = "linux-x86_64"
        asset = '\.zip$'
    "#;

    #[test]
    fn config_and_save_folders_count_as_synced() {
        let set_up = manifest(&format!("{BASE}\n[setup]\nformat = \"ini\"\n[setup.config]\nwindows-x86_64 = \"{{program_dir}}/a.ini\"\n[setup.always.Paths]\nSaves = \"{{saves}}/x\"\n"));
        assert_eq!(of(&set_up, "windows-x86_64"), SaveSupport::Synced);
        // No config file on Linux: nothing points it at the save folder there.
        assert!(matches!(of(&set_up, "linux-x86_64"), SaveSupport::NotSynced { .. }));
        let bridged = manifest(&format!("{BASE}\n[[saves]]\nplatform = \"*\"\npath = \"{{rom_dir}}\"\n"));
        assert_eq!(of(&bridged, "linux-x86_64"), SaveSupport::Synced);
        assert!(matches!(of(&bridged, "android"), SaveSupport::NotSynced { .. }));
    }

    #[test]
    fn unknown_saves_are_never_silent() {
        let plain = manifest(BASE);
        let support = of(&plain, "windows-x86_64");
        assert!(!support.synced());
        assert!(support.note("Emu").unwrap().starts_with("Saves from Emu are not synced"));
        let explained = manifest(&format!("saves_note = \"saves are folders.\"\n{BASE}"));
        assert_eq!(of(&explained, "windows-x86_64"), SaveSupport::NotSynced { reason: "saves are folders.".into() });
        let none = manifest(&format!("no_saves = true\n{BASE}"));
        assert!(of(&none, "android").synced());
    }

    #[test]
    fn console_save_folders_only_cover_their_consoles() {
        let m = manifest(&format!("{BASE}\n[[saves]]\nplatform = \"*\"\npath = \"{{rom_dir}}\"\nsystems = [\"gba\"]\n"));
        assert_eq!(for_game(&m, "linux-x86_64", "gba"), SaveSupport::Synced);
        assert!(!for_game(&m, "linux-x86_64", "gb").synced());
    }

    #[test]
    fn ports_follow_their_profile() {
        let port = manifest(
            r#"
            id = "port"
            name = "Port"
            kind = "port"
            [source]
            github = "a/port"
            [[games]]
            platform = "n64"
            title = "Game"
            [[builds]]
            platform = "windows-x86_64"
            asset = '\.zip$'
            "#,
        );
        assert_eq!(of(&port, "windows-x86_64"), SaveSupport::FromProfile);
        assert_eq!(for_port(&port, "windows-x86_64", Some(true)), SaveSupport::Synced);
        assert!(!for_port(&port, "windows-x86_64", Some(false)).synced());
        assert!(!for_port(&port, "windows-x86_64", None).synced());
    }

    /// Every emulator says how its saves sync on each platform it is built for, or why they
    /// can't, so a new catalog entry can't leave players losing saves without a word.
    #[test]
    fn every_emulator_declares_its_saves() {
        let mut missing = Vec::new();
        for m in crate::catalog::tests::profiles().iter().filter(|m| m.kind == Kind::Emulator) {
            for b in m.builds.iter().filter(|b| b.platform != "android") {
                let declared = m.no_saves || m.saves_note.is_some() || of(m, &b.platform).synced();
                if !declared {
                    missing.push(format!("{} ({})", m.id, b.platform));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "These emulators don't say where their saves go. Point them at {{saves}} in [setup], add [[saves]], or explain with saves_note / no_saves: {}",
            missing.join(", ")
        );
    }
}
