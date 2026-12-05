//! A native port may save a tree of arbitrary files. Package its declared locations as
//! one deterministic archive so RomM's file-based conflict handling keeps the tree whole.
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use serde::{Deserialize, Serialize};
use super::{paths::{relative, Paths}, profile::Profile};

#[derive(Debug, Clone)]
struct Slot { root: PathBuf, pattern: Option<String> }

#[derive(Debug, Clone)]
pub struct Saves { slots: Vec<Slot>, archive: PathBuf, baseline: PathBuf, capture_guard: PathBuf, excluded: Vec<PathBuf> }

#[derive(Serialize, Deserialize)]
struct Stamp { seconds: u64, nanos: u32 }

#[derive(Serialize, Deserialize)]
struct Index { slots: Vec<bool>, times: BTreeMap<String, Stamp> }

fn matches(pattern: &str, name: &str) -> bool {
    let parts: Vec<_> = pattern.split('*').collect();
    let mut rest = name;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(tail) = rest.strip_prefix(part) else { return false };
            rest = tail;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(at) = rest.find(part) else { return false };
            rest = &rest[at + part.len()..];
        }
    }
    rest.is_empty()
}

impl Saves {
    pub fn new(profile: &Profile, paths: &Paths, save_dir: &Path, id: &str) -> Result<Self, String> {
        let mut declared = profile.saves.clone();
        if declared.is_empty() {
            if let Some(places) = profile.folders.get("saves") {
                declared.push(paths.writable_place(places)?.to_string_lossy().into_owned());
            }
        }
        let mut slots = Vec::new();
        for template in declared {
            // Resolve a wildcard's parent separately: passing its literal `*`
            // through Windows path metadata checks produces ERROR_INVALID_NAME.
            let normalized = template.replace('\\', "/");
            let has_wildcard = normalized.contains('*');
            let path = if has_wildcard {
                let (parent, leaf) = normalized.rsplit_once('/').ok_or("A save wildcard must include a parent folder")?;
                if leaf.is_empty() || leaf == "." || leaf == ".." { return Err("Invalid save pattern".into()); }
                if parent.contains('*') { return Err("A save wildcard is allowed only in the filename".into()); }
                let parent = if Path::new(parent).is_absolute() && !parent.contains('{') {
                    if !profile.saves.is_empty() { return Err("Save paths must use a manifest folder placeholder".into()); }
                    PathBuf::from(parent)
                } else { paths.writable_path(parent)? };
                parent.join(leaf)
            } else if Path::new(&template).is_absolute() && !template.contains('{') {
                if !profile.saves.is_empty() { return Err("Save paths must use a manifest folder placeholder".into()); }
                PathBuf::from(template)
            } else { paths.writable_path(&template)? };
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let pattern = name.contains('*').then(|| name.into_owned());
            if path.parent().is_some_and(|p| p.to_string_lossy().contains('*')) {
                return Err("A save wildcard is allowed only in the filename".into());
            }
            slots.push(if pattern.is_some() {
                Slot { root: path.parent().ok_or("Invalid save pattern")?.into(), pattern }
            } else { Slot { root: path, pattern: None } });
        }
        for (i, a) in slots.iter().enumerate() {
            for b in slots.iter().skip(i + 1) {
                if a.pattern.is_none() && b.pattern.is_none() && paths_overlap(&a.root, &b.root) { return Err("Declared save locations overlap and cannot be archived safely".into()); }
            }
        }
        let safe_id: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        let mut excluded: Vec<_> = paths.values.iter().filter(|(key, _)| key.starts_with("input:")).map(|(_, value)| PathBuf::from(value)).collect();
        for input in &profile.inputs { if let Some(destination) = &input.destination { excluded.push(relative(&paths.install, destination)?); } }
        excluded.extend(super::managed::Delivery::new(paths)?.owned());
        if let Some(start) = &profile.start { if let Ok(program) = paths.program(&start.program) { excluded.push(program); } }
        if let Some(prepare) = &profile.prepare { if let Ok(program) = paths.program(&prepare.program) { excluded.push(program); } }
        let baseline = paths.path(&format!("{{data}}/.romora-save-baseline-{safe_id}.json"))?;
        let capture_guard = paths.path(&format!("{{data}}/.romora-save-capture-blocked-{safe_id}"))?;
        excluded.push(save_dir.join(format!("{safe_id}.romora-saves.zip")));
        Ok(Self { slots, archive: save_dir.join(format!("{safe_id}.romora-saves.zip")), baseline, capture_guard, excluded })
    }

    fn private(&self, path: &Path) -> bool {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        let ext = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        name.starts_with(".romora") || name.contains(".romora-") || name.ends_with(".romora-backup") || path.components().any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case("cache")) || ["prod.keys", "title.keys", "common.key"].contains(&name.as_str()) || ["exe", "dll", "so", "appimage", "iso", "rom", "z64", "n64", "v64", "zip", "7z", "tar", "nup", "nsp", "xci", "keys"].contains(&ext.as_str()) || path.metadata().is_ok_and(|m| m.len() > 64 * 1024 * 1024) || self.excluded.iter().any(|p| path == p || path.starts_with(p))
    }

    pub fn collect(&self) -> Result<(), String> {
        if std::fs::symlink_metadata(&self.capture_guard).is_ok() { return Ok(()); }
        if self.slots.is_empty() { return Ok(()); }
        let current_archive_hash = self.archive.exists().then(|| super::managed::hash(&self.archive)).transpose()?;
        if let Some(current) = &current_archive_hash {
            let baseline = std::fs::read_to_string(&self.baseline).ok();
            // A changed archive is a newer cloud or user-restored snapshot. Keep it
            // intact until restore() has applied it and advanced our baseline.
            if baseline.as_deref().is_none_or(|known| known != current) { return Ok(()); }
        }
        let mut files = BTreeMap::new();
        let kinds: Vec<_> = self.slots.iter().map(|s| s.root.is_file()).collect();
        for (index, slot) in self.slots.iter().enumerate() {
            if slot.root.is_file() {
                if slot.root.is_file() && !self.private(&slot.root) { files.insert(format!("{index}/file"), slot.root.clone()); }
            } else {
                if slot.root.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("cache")) { continue; }
                self.walk(index, slot, &slot.root, &mut files)?;
            }
        }
        // No local files must not overwrite a downloaded archive on a fresh device.
        if files.is_empty() { return Ok(()); }
        if files.len() > 9_999 { return Err("A save snapshot contains too many files".into()); }
        let targets: Vec<_> = files.values().collect();
        for (i, path) in targets.iter().enumerate() {
            let normalized = path.to_string_lossy().replace('\\', "/").to_lowercase();
            if targets.iter().skip(i + 1).any(|other| {
                let other = other.to_string_lossy().replace('\\', "/").to_lowercase();
                normalized == other || normalized.starts_with(&(other.clone() + "/")) || other.starts_with(&(normalized.clone() + "/"))
            }) { return Err("Declared save locations overlap and cannot be archived safely".into()); }
        }
        let mut total = 0u64;
        let mut estimated_metadata = 64usize;
        for (name, path) in &files {
            if name.len() > 4096 { return Err("A save archive path is too long".into()); }
            estimated_metadata = estimated_metadata.checked_add(name.len() + 96).ok_or("Save archive metadata is too large")?;
            if estimated_metadata > 1024 * 1024 { return Err("Save archive metadata is too large".into()); }
            let size = path.metadata().map_err(|e| e.to_string())?.len();
            if size > 64 * 1024 * 1024 { return Err("A save archive entry is larger than 64 MiB".into()); }
            total = total.checked_add(size).ok_or("Save snapshot is too large")?;
            if total > 512 * 1024 * 1024 { return Err("Save snapshot is larger than 512 MiB".into()); }
        }
        let mut stamps = BTreeMap::new();
        let mut actual_total = 0u64;
        let mut newest_save_time = UNIX_EPOCH;
        let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
        for (name, path) in files {
            let time = path.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH).duration_since(UNIX_EPOCH).unwrap_or_default();
            newest_save_time = newest_save_time.max(UNIX_EPOCH + time);
            stamps.insert(name.clone(), Stamp { seconds: time.as_secs(), nanos: time.subsec_nanos() });
            archive.start_file(name, options).map_err(|e| e.to_string())?;
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let copied = std::io::copy(&mut file.take(64 * 1024 * 1024 + 1), &mut archive).map_err(|e| e.to_string())?;
            if copied > 64 * 1024 * 1024 { return Err("A save archive entry is larger than 64 MiB".into()); }
            actual_total = actual_total.checked_add(copied).ok_or("Save snapshot is too large")?;
            if actual_total > 512 * 1024 * 1024 { return Err("Save snapshot is larger than 512 MiB".into()); }
        }
        archive.start_file(".romora-times.json", options).map_err(|e| e.to_string())?;
        let metadata = serde_json::to_vec(&Index { slots: kinds, times: stamps }).map_err(|e| e.to_string())?;
        if metadata.len() > 1024 * 1024 { return Err("Save archive metadata is too large".into()); }
        archive.write_all(&metadata).map_err(|e| e.to_string())?;
        let bytes = archive.finish().map_err(|e| e.to_string())?.into_inner();
        if std::fs::read(&self.archive).ok().as_deref() != Some(bytes.as_slice()) {
            std::fs::create_dir_all(self.archive.parent().ok_or("Invalid save archive")?).map_err(|e| e.to_string())?;
            let temp = unique_sidecar(&self.archive, "archive-tmp")?;
            if let Err(error) = std::fs::write(&temp, bytes) { let _ = std::fs::remove_file(&temp); return Err(error.to_string()); }
            let backup = if self.archive.exists() {
                let path = unique_sidecar(&self.archive, "archive-backup")?;
                std::fs::remove_file(&path).map_err(|e| e.to_string())?;
                Some(path)
            } else { None };
            if let Some(path) = &backup {
                if let Err(error) = std::fs::rename(&self.archive, path) { let _ = std::fs::remove_file(&temp); return Err(error.to_string()); }
            }
            if let Err(error) = std::fs::rename(&temp, &self.archive) {
                if let Some(path) = &backup { let _ = std::fs::rename(path, &self.archive); }
                let _ = std::fs::remove_file(temp);
                return Err(error.to_string());
            }
        }
        // RomM may resolve conflicts from the archive file's mtime. Keep it tied to
        // the newest actual save instead of the time this archive was repacked.
        std::fs::File::options().write(true).open(&self.archive).and_then(|f| f.set_modified(newest_save_time)).map_err(|e| e.to_string())?;
        self.set_baseline()?;
        Ok(())
    }

    fn walk(&self, index: usize, slot: &Slot, dir: &Path, files: &mut BTreeMap<String, PathBuf>) -> Result<(), String> {
        if !dir.exists() { return Ok(()); }
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_symlink() || name.eq_ignore_ascii_case("cache") || self.private(&entry.path()) || name.to_ascii_lowercase().contains(".romora-backup") { continue; }
            if kind.is_dir() && slot.pattern.is_none() { self.walk(index, slot, &entry.path(), files)?; }
            if kind.is_file() && slot.pattern.as_ref().is_none_or(|p| matches(p, &name)) {
                let name = entry.path().strip_prefix(&slot.root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                if files.len() >= 9_999 { return Err("A save snapshot contains too many files".into()); }
                files.insert(format!("{index}/{name}"), entry.path());
            }
        }
        Ok(())
    }

    pub fn restore(&self) -> Result<(), String> {
        if self.slots.is_empty() { return Ok(()); }
        if !self.archive.exists() { return Ok(()); }
        let file = std::fs::File::open(&self.archive).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Invalid port save archive: {e}"))?;
        let index: Index = {
            let entry = archive.by_name(".romora-times.json").map_err(|e| e.to_string())?;
            if entry.size() > 1024 * 1024 { return Err("Save archive metadata is too large".into()); }
            let mut bytes = Vec::new();
            entry.take(1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            if bytes.len() > 1024 * 1024 { return Err("Save archive metadata is too large".into()); }
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?
        };
        if archive.len() > 10_000 { return Err("A save archive contains too many entries".into()); }
        if index.slots.len() != self.slots.len() { return Ok(()); }
        if index.times.len() > 10_000 { return Err("A save archive contains too much metadata".into()); }
        // Validate every destination before replacing even one save.
        let mut targets = Vec::new();
        let mut seen = BTreeSet::new();
        let mut metadata_entries = 0;
        let mut total = 0u64;
        for i in 0..archive.len() {
            let entry = archive.by_index(i).map_err(|e| e.to_string())?;
            let name = entry.name().map_err(|e| e.to_string())?.into_owned();
            if name == ".romora-times.json" { metadata_entries += 1; continue; }
            if !seen.insert(name.clone()) { return Err("A save archive contains duplicate paths".into()); }
            if !entry.is_file() || entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) { return Err("A save archive contains a link or directory".into()); }
            if entry.size() > 64 * 1024 * 1024 { return Err("A save archive entry is larger than 64 MiB".into()); }
            total = total.checked_add(entry.size()).ok_or("Save archive is too large")?;
            if total > 512 * 1024 * 1024 { return Err("Save archive is larger than 512 MiB".into()); }
            let (slot_id, rest) = name.split_once('/').ok_or("Invalid save archive entry")?;
            if rest.is_empty() || rest.starts_with('/') || rest.contains('\\') { return Err("Invalid save archive entry".into()); }
            if rest.split('/').any(|part| part.eq_ignore_ascii_case("cache")) { return Err("A save archive cannot restore cache files".into()); }
            let slot_index = slot_id.parse::<usize>().map_err(|_| "Invalid save slot")?;
            let slot = self.slots.get(slot_index).ok_or("Save locations changed; the save archive cannot be restored automatically")?;
            let target = if index_file(&index, slot_index, &self.slots)? {
                if slot.root.exists() && !slot.root.is_file() { return Err("A file save location is a directory on this device".into()); }
                if rest != "file" { return Err("Invalid single-file save entry".into()); }
                let parent = slot.root.parent().ok_or("Invalid save file")?;
                relative(parent, &slot.root.file_name().unwrap_or_default().to_string_lossy())?
            } else {
                if slot.root.exists() && !slot.root.is_dir() { return Err("A folder save location is a file on this device".into()); }
                if let Some(pattern) = &slot.pattern {
                    if rest.contains('/') || !matches(pattern, rest) { return Err("A save archive entry does not match its declared pattern".into()); }
                }
                relative(&slot.root, rest)?
            };
            if self.private(&target) { return Err("The save archive includes a game input or key file".into()); }
            let stamp = index.times.get(&name).ok_or("Save archive is missing file timestamp metadata")?;
            if stamp.nanos >= 1_000_000_000 || stamp.seconds > i64::MAX as u64 { return Err("Invalid save timestamp".into()); }
            targets.push((i, name, target));
        }
        if metadata_entries != 1 { return Err("Save archive must contain exactly one metadata index".into()); }
        if index.times.keys().any(|name| !seen.contains(name)) { return Err("Save archive metadata refers to a missing file".into()); }
        let target_paths: Vec<_> = targets.iter().map(|(_, _, p)| p).collect();
        for (i, path) in target_paths.iter().enumerate() {
            let normalized = path.to_string_lossy().replace('\\', "/").to_lowercase();
            if target_paths.iter().skip(i + 1).any(|other| {
                let other = other.to_string_lossy().replace('\\', "/").to_lowercase();
                normalized == other || normalized.starts_with(&(other.clone() + "/")) || other.starts_with(&(normalized.clone() + "/"))
            }) {
                return Err("Save archive contains overlapping destination paths".into());
            }
        }
        // Read and validate the entire archive before changing any player file.
        let mut staged = Vec::with_capacity(targets.len());
        for (i, name, target) in targets {
            let entry = archive.by_index(i).map_err(|e| e.to_string())?;
            let expected_size = entry.size();
            let mut bytes = Vec::with_capacity(expected_size as usize);
            entry.take(64 * 1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            if bytes.len() as u64 != expected_size { return Err("Invalid save archive entry size".into()); }
            staged.push((name, target, bytes));
        }
        // Stage every replacement beside its destination before mutating anything.
        let mut staged_writes: Vec<(String, PathBuf, PathBuf, PathBuf)> = Vec::new();
        let restore_targets: Vec<_> = staged.iter().map(|(name, target, _)| (name.clone(), target.clone())).collect();
        let stage_result = (|| -> Result<(), String> {
            for (name, target, bytes) in staged {
                if std::fs::read(&target).ok().as_deref() == Some(bytes.as_slice()) { continue; }
                if let Some(parent) = target.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
                relative(target.parent().ok_or("Invalid save path")?, &target.file_name().ok_or("Invalid save path")?.to_string_lossy())?;
                let temp = unique_sidecar(&target, "tmp")?;
                if let Err(e) = std::fs::write(&temp, bytes) { let _ = std::fs::remove_file(&temp); return Err(e.to_string()); }
                let backup = if target.exists() {
                    let path = match unique_sidecar(&target, "backup") { Ok(path) => path, Err(error) => { let _ = std::fs::remove_file(&temp); return Err(error); } };
                    if let Err(e) = std::fs::remove_file(&path) { let _ = std::fs::remove_file(&temp); return Err(e.to_string()); }
                    path
                } else { PathBuf::new() };
                let Some(stamp) = index.times.get(&name) else { let _ = std::fs::remove_file(&temp); if !backup.as_os_str().is_empty() { let _ = std::fs::remove_file(&backup); } return Err("Save archive is missing file timestamp metadata".into()); };
                let Some(time) = UNIX_EPOCH.checked_add(Duration::new(stamp.seconds, stamp.nanos)) else { let _ = std::fs::remove_file(&temp); if !backup.as_os_str().is_empty() { let _ = std::fs::remove_file(&backup); } return Err("Invalid save timestamp".into()); };
                if let Err(e) = std::fs::File::options().write(true).open(&temp).and_then(|f| f.set_modified(time)) {
                    let _ = std::fs::remove_file(&temp); if !backup.as_os_str().is_empty() { let _ = std::fs::remove_file(&backup); }
                    return Err(e.to_string());
                }
                staged_writes.push((name, target, temp, backup));
            }
            Ok(())
        })();
        if let Err(error) = stage_result {
            for (_, _, temp, backup) in &staged_writes { let _ = std::fs::remove_file(temp); if !backup.as_os_str().is_empty() { let _ = std::fs::remove_file(backup); } }
            return Err(error);
        }
        let mut committed: Vec<(PathBuf, PathBuf)> = Vec::new();
        for (_, target, temp, backup) in &staged_writes {
            let result = (|| {
                if !backup.as_os_str().is_empty() { std::fs::rename(target, backup)?; }
                std::fs::rename(temp, target)
            })();
            if let Err(error) = result {
                for (dest, old) in committed.iter().rev() { let _ = std::fs::remove_file(dest); if !old.as_os_str().is_empty() { let _ = std::fs::rename(old, dest); } }
                for (_, _, staged, _) in &staged_writes { let _ = std::fs::remove_file(staged); }
                if !backup.as_os_str().is_empty() && !target.exists() { let _ = std::fs::rename(backup, target); }
                return Err(error.to_string());
            }
            committed.push((target.clone(), backup.clone()));
        }
        let mut timestamped = Vec::new();
        for (name, target) in &restore_targets {
            if let Some(stamp) = index.times.get(name) {
                let time: SystemTime = UNIX_EPOCH.checked_add(Duration::new(stamp.seconds, stamp.nanos)).ok_or("Invalid save timestamp")?;
                let old_time = std::fs::metadata(target).ok().and_then(|m| m.modified().ok());
                if let Err(error) = std::fs::File::options().write(true).open(target).and_then(|f| f.set_modified(time)) {
                    for (dest, old) in committed.iter().rev() { let _ = std::fs::remove_file(dest); if !old.as_os_str().is_empty() { let _ = std::fs::rename(old, dest); } }
                    for (changed, old_time) in timestamped.iter().rev() {
                        if committed.iter().any(|(dest, _)| dest == changed) { continue; }
                        if let Some(old_time) = old_time { if let Ok(f) = std::fs::File::options().write(true).open(changed) { let _ = f.set_modified(*old_time); } }
                    }
                    for (_, changed, temp, _) in &staged_writes { let _ = std::fs::remove_file(temp); if !changed.exists() { let _ = std::fs::remove_file(changed); } }
                    return Err(error.to_string());
                }
                timestamped.push((target.clone(), old_time));
            }
        }
        self.set_baseline()?;
        Ok(())
    }

    fn set_baseline(&self) -> Result<(), String> {
        let hash = super::managed::hash(&self.archive)?;
        if let Some(parent) = self.baseline.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        std::fs::write(&self.baseline, hash).map_err(|e| e.to_string())
    }

    /// Persistently suppress capture until setup has fully succeeded.
    pub fn block_capture(&self) -> Result<(), String> {
        if let Some(parent) = self.capture_guard.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&self.capture_guard) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Allow the next normal save capture after defaults and preparation succeed.
    pub fn allow_capture(&self) -> Result<(), String> {
        match std::fs::remove_file(&self.capture_guard) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

fn unique_sidecar(target: &Path, suffix: &str) -> Result<PathBuf, String> {
    let parent = target.parent().ok_or("Invalid save path")?;
    let name = target.file_name().ok_or("Invalid save path")?.to_string_lossy();
    for n in 0..1000u32 {
        let candidate = parent.join(format!(".{name}.romora-{suffix}-{}-{n}", std::process::id()));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(file) => { drop(file); return Ok(candidate); }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Could not create a unique save staging file".into())
}

fn paths_overlap(a: &Path, b: &Path) -> bool {
    let a = a.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    let b = b.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    a == b || a.starts_with(&(b.clone() + "/")) || b.starts_with(&(a + "/"))
}

fn index_file(index: &Index, at: usize, slots: &[Slot]) -> Result<bool, String> {
    let file = *index.slots.get(at).ok_or("Invalid archive save slot")?;
    if slots[at].pattern.is_some() && file { return Err("A wildcard save slot cannot contain a single-file save".into()); }
    Ok(file)
}
