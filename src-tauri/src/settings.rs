//! User settings that change how Romora picks and syncs things.

use serde::{Deserialize, Serialize};

/// What to do when a save changed both locally and on RomM since the last sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    /// Keep whichever save was modified last.
    #[default]
    KeepNewest,
    KeepLocal,
    KeepRemote,
    /// Ask the player each time.
    Ask,
}

/// Which kind of option to put first on a game's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreferredKind {
    /// Rank purely by player scores.
    #[default]
    BestRated,
    Recomps,
    Emulators,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    #[serde(default)]
    pub preferred_kind: PreferredKind,
    /// Catalog ids the player always wants first when they apply, in order.
    #[serde(default)]
    pub preferred_ids: Vec<String>,
    /// Look up box art for folder games on libretro-thumbnails. Off unless the player turns
    /// it on; pictures kept next to the games are always used.
    #[serde(default)]
    pub folder_artwork: bool,
}
