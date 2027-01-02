//! When this device last sent RomM each game's saves, in `<saves folder>/.romora/uploads.json`.
//!
//! RomM sets a game's "last played" to the moment it receives a save. A save sent later than it
//! was made would say the game was just played, so Romora leaves those times out.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::records::meta_dir;
use crate::romm::{self, Rom};

static LOCK: Mutex<()> = Mutex::new(());
/// RomM sets "last played" a little after the save's own time.
const SLACK: i64 = 60;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Upload {
    /// Unix seconds, by RomM's clock.
    at: i64,
    /// When RomM said the game was last played before that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    played: Option<i64>,
}

impl Upload {
    fn without(&self, last_played: i64) -> Option<i64> {
        if last_played <= self.at + SLACK { self.played } else { Some(last_played) }
    }
}

type Uploads = BTreeMap<i64, Upload>;

fn load(saves_root: &Path) -> Uploads {
    crate::json_file::read_json(&meta_dir(saves_root).join("uploads.json")).unwrap_or_default()
}

/// RomM has a save of `rom` from this device since `at` (its `updated_at`).
pub(super) fn sent(saves_root: &Path, rom: &Rom, at: &str) {
    let Some(at) = romm::parse_time(at) else { return };
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = load(saves_root);
    let before = all.get(&rom.id).cloned().unwrap_or_default();
    let said = rom.rom_user.as_ref().and_then(|u| u.last_played.as_deref()).and_then(romm::parse_time);
    let played = said.and_then(|t| before.without(t)).max(before.played);
    all.insert(rom.id, Upload { at, played });
    crate::json_file::write_json(&meta_dir(saves_root).join("uploads.json"), &all);
}

/// When each game was last played, from what RomM says (ISO 8601): without the times that are
/// only this device's uploads.
#[derive(Default)]
pub(crate) struct Played(Uploads);

impl Played {
    pub(crate) fn load(saves_root: &Path) -> Self {
        Self(load(saves_root))
    }

    pub(crate) fn of(&self, rom_id: i64, last_played: Option<&str>) -> Option<i64> {
        let said = last_played.and_then(romm::parse_time)?;
        self.0.get(&rom_id).map_or(Some(said), |u| u.without(said))
    }
}
