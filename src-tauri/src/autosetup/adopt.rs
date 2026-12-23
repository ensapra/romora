//! Bringing settings and data a program kept elsewhere into its install, once.

use std::path::{Path, PathBuf};

use super::values::Values;

use crate::catalog;

use super::folders::LEGACY_PROFILE;
use super::{config, values};

/// Brings the folders older Romora kept in `<emulators>/.profiles/<id>/` into the install,
/// once, when there are any.
pub(super) fn adopt_legacy_profile(values: &Values) {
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
pub(super) fn adopt(list: &[catalog::Adopt], values: &Values) {
    for a in list {
        let Ok(to) = values.fill(&a.to) else { continue };
        let Ok(from) = values.fill(&a.from) else { continue };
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
