//! What both sides held after the last sync, remembered in `<saves folder>/.romora/sync.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager};

use super::files::write_atomic;

pub(crate) const META_DIR: &str = ".romora";

/// What both sides held after the last sync of one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub sha1: String,
    /// RomM's `updated_at` for that version, so an unchanged remote save needs no download.
    pub remote_updated_at: String,
    /// The player kept this save on this device only (it was gone from RomM): it is not
    /// uploaded again and not asked about again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local_only: bool,
}

type Records = BTreeMap<String, Record>;

pub(super) fn record_key(rom_id: i64, file: &str) -> String {
    format!("{rom_id}/{file}")
}

pub(super) fn meta_dir(saves_root: &Path) -> PathBuf {
    saves_root.join(META_DIR)
}

pub(crate) fn load_records(saves_root: &Path) -> Records {
    std::fs::read_to_string(meta_dir(saves_root).join("sync.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub(crate) fn save_records(saves_root: &Path, records: &Records) -> Result<(), String> {
    let dir = meta_dir(saves_root);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(records).map_err(|e| e.to_string())?;
    write_atomic(&dir.join("sync.json"), text.as_bytes())
}

/// Forgets what one game's saves held at their last sync (a new playthrough starts afresh).
pub(crate) fn forget_records(saves_root: &Path, rom_id: i64) -> Result<(), String> {
    let mut records = load_records(saves_root);
    let prefix = format!("{rom_id}/");
    records.retain(|k, _| !k.starts_with(&prefix));
    save_records(saves_root, &records)
}
