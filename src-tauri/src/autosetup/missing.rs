//! Whether a console's required BIOS files are there, and what to tell the player if not.

use std::path::Path;

use serde::Serialize;

use crate::catalog::Manifest;

use super::bios;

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
