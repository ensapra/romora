//! Bringing settings and data a program kept elsewhere into its install, once.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::catalog;

use super::folders::LEGACY_PROFILE;
use super::values::Values;

/// Brings the folders older Romora kept in `<emulators>/.profiles/<id>/` into the install,
/// once, when there are any.
pub(super) fn adopt_legacy_profile(values: &Values) {
    let Ok(old) = values.fill(&format!("{{{LEGACY_PROFILE}}}")) else { return };
    let legacy: Vec<catalog::Adopt> = [("config", "config_home"), ("data", "data_home"), ("home", "profile_home")]
        .into_iter()
        .filter(|(sub, _)| Path::new(&old).join(sub).is_dir())
        .map(|(sub, new)| catalog::Adopt { from: format!("{{{LEGACY_PROFILE}}}/{sub}"), to: format!("{{{new}}}"), if_empty: false })
        .collect();
    adopt(&legacy, values);
}

/// Lists, inside an adopt destination, the sources already brought in.
const ADOPTED_FILE: &str = ".romora-adopted";

/// Brings data a program kept in the player's own folders into its portable place, once per
/// source: files already there win (with `if_empty`, any file there keeps the whole source
/// out), and the original folder is left as it was. A failure is logged and never stops the game.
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
        let source = newest_match(&from).filter(|_| !a.if_empty || newest_file(&to).is_none());
        let copied = match source {
            Some(from) => copy_missing(&from, &to).inspect_err(|_| {
                // Half of it would keep the rest out for good. Nothing else was there.
                if a.if_empty {
                    empty(&to);
                }
            }),
            None => std::fs::create_dir_all(&to),
        };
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

/// The folder `from` names. With `*` in it, the match with the most recently changed file: the
/// folder's own time says when it was unpacked, not when it was last played.
fn newest_match(from: &Path) -> Option<PathBuf> {
    let mut found = vec![PathBuf::new()];
    for part in from.components() {
        let name = part.as_os_str().to_string_lossy();
        if !name.contains('*') {
            found.iter_mut().for_each(|dir| dir.push(part));
            continue;
        }
        let re = regex_lite::Regex::new(&crate::addons::script::glob_regex(&name)).ok()?;
        found = found
            .iter()
            .filter_map(|dir| std::fs::read_dir(dir).ok())
            .flat_map(|entries| entries.flatten())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && re.is_match(&e.file_name().to_string_lossy()))
            .map(|e| e.path())
            .collect();
    }
    found.retain(|dir| dir.is_dir());
    found.into_iter().max_by_key(|dir| newest_file(dir))
}

/// When the most recently changed file in `dir` changed; None without any. Romora's own record
/// doesn't count.
fn newest_file(dir: &Path) -> Option<SystemTime> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let kind = e.file_type().ok()?;
            if kind.is_dir() {
                return newest_file(&e.path());
            }
            (e.file_name() != ADOPTED_FILE).then(|| e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH))
        })
        .max()
}

/// Removes everything in `dir` but Romora's record.
fn empty(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_name() != ADOPTED_FILE) {
        let path = entry.path();
        let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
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
