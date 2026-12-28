//! A native port may save a tree of arbitrary files. Package its declared locations as
//! one deterministic archive so RomM's file-based conflict handling keeps the tree whole.
//! Each file sits under the last name of its declared folder: `{data}/saves` -> `saves/...`.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use crate::{left_saves, save_files};
use super::{paths::{relative, Paths}, profile::Profile};

/// `label`: the slot's folder in the archive, from the profile rather than this device's path.
#[derive(Debug, Clone)]
struct Slot { root: PathBuf, pattern: Option<String>, label: String }

#[derive(Debug, Clone)]
pub struct Saves { slots: Vec<Slot>, archive: PathBuf, baseline: PathBuf, capture_guard: PathBuf, excluded: Vec<PathBuf> }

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
        let mut labels: Vec<(String, String)> = Vec::new();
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
            // A single file or a wildcard shares its folder's label; which a plain path is may
            // differ until the game has run, so it is always labelled by its own name.
            let folder = if pattern.is_some() { normalized.rsplit_once('/').map_or("", |(parent, _)| parent) } else { normalized.trim_end_matches('/') };
            let label = label(&mut labels, folder);
            slots.push(if pattern.is_some() {
                Slot { root: path.parent().ok_or("Invalid save pattern")?.into(), pattern, label }
            } else { Slot { root: path, pattern: None, label } });
        }
        for (i, a) in slots.iter().enumerate() {
            for b in slots.iter().skip(i + 1) {
                if a.pattern.is_none() && b.pattern.is_none() && paths_overlap(&a.root, &b.root) { return Err("Declared save locations overlap and cannot be archived safely".into()); }
            }
        }
        let safe_id: String = crate::text::id_file_name(id);
        let mut excluded: Vec<_> = paths.values.iter().filter(|(key, _)| key.starts_with("input:")).map(|(_, value)| PathBuf::from(value)).collect();
        for input in &profile.inputs { if let Some(destination) = &input.destination { excluded.push(relative(&paths.install, destination)?); } }
        excluded.extend(super::managed::Delivery::new(paths)?.owned());
        if let Some(start) = &profile.start { if let Ok(program) = paths.program(&start.program) { excluded.push(program); } }
        if let Some(prepare) = &profile.prepare { if let Ok(program) = paths.program(&prepare.program) { excluded.push(program); } }
        let baseline = paths.path(&format!("{{data}}/.romora-save-baseline-{safe_id}.json"))?;
        let capture_guard = paths.path(&format!("{{data}}/.romora-save-capture-blocked-{safe_id}"))?;
        excluded.push(save_dir.join(format!("{safe_id}{}", save_files::ARCHIVE)));
        Ok(Self { slots, archive: save_dir.join(format!("{safe_id}{}", save_files::ARCHIVE)), baseline, capture_guard, excluded })
    }

    fn private(&self, path: &Path) -> bool {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        let ext = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        name.starts_with(".romora") || name.contains(".romora-") || name.ends_with(".romora-backup") || path.components().any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case("cache")) || ["prod.keys", "title.keys", "common.key"].contains(&name.as_str()) || ["exe", "dll", "so", "appimage", "iso", "rom", "z64", "n64", "v64", "zip", "7z", "tar", "nup", "nsp", "xci", "keys"].contains(&ext.as_str()) || path.metadata().is_ok_and(|m| m.len() > 64 * 1024 * 1024) || self.excluded.iter().any(|p| path == p || path.starts_with(p))
    }

    pub fn collect(&self) -> Result<(), String> {
        if std::fs::symlink_metadata(&self.capture_guard).is_ok() { return Ok(()); }
        if self.slots.is_empty() || self.left_behind()? { return Ok(()); }
        let current_archive_hash = self.archive.exists().then(|| super::managed::hash(&self.archive)).transpose()?;
        if let Some(current) = &current_archive_hash {
            let baseline = std::fs::read_to_string(&self.baseline).ok();
            // A changed archive is a newer cloud or user-restored snapshot. Keep it
            // intact until restore() has applied it and advanced our baseline.
            if baseline.as_deref().is_none_or(|known| known != current) { return Ok(()); }
        }
        self.pack()
    }

    /// What tells this port's folders apart in the note of an earlier playthrough switch.
    fn place(&self) -> String { self.baseline.to_string_lossy().into_owned() }

    fn save_dir(&self) -> Result<&Path, String> { self.archive.parent().ok_or_else(|| "Invalid save archive".into()) }

    /// Whether the port's folders still hold the save of a playthrough the game left.
    fn left_behind(&self) -> Result<bool, String> { Ok(left_saves::Left::at(self.save_dir()?, &self.place())?.is_some()) }

    /// Moves the save of a playthrough the game left out of the port's folders, into the backups.
    fn clear_left_behind(&self) -> Result<(), String> {
        if !self.left_behind()? { return Ok(()); }
        let archive = self.archive.file_name().unwrap_or_default().to_string_lossy();
        let roots: Vec<&Path> = self.slots.iter().map(|s| s.root.as_path()).collect();
        left_saves::move_to_backups(self.save_dir()?, Some(&archive), &self.files()?, &roots).map(drop)
    }

    fn pack(&self) -> Result<(), String> {
        let files = self.files()?;
        // No local files must not overwrite a downloaded archive on a fresh device.
        if files.is_empty() { return Ok(()); }
        save_files::before_first_archive(&self.archive)?;
        save_files::pack(&files, &self.archive)?;
        self.set_baseline()
    }

    /// The port's save files, by their name in the archive.
    fn files(&self) -> Result<BTreeMap<String, PathBuf>, String> {
        let mut files = BTreeMap::new();
        for slot in &self.slots {
            if slot.root.is_file() {
                if !self.private(&slot.root) { files.insert(slot.label.clone(), slot.root.clone()); }
            } else {
                if slot.root.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("cache")) { continue; }
                self.walk(slot, &slot.root, &mut files)?;
            }
        }
        let targets: Vec<_> = files.values().collect();
        for (i, path) in targets.iter().enumerate() {
            let normalized = path.to_string_lossy().replace('\\', "/").to_lowercase();
            if targets.iter().skip(i + 1).any(|other| {
                let other = other.to_string_lossy().replace('\\', "/").to_lowercase();
                normalized == other || normalized.starts_with(&(other.clone() + "/")) || other.starts_with(&(normalized.clone() + "/"))
            }) { return Err("Declared save locations overlap and cannot be archived safely".into()); }
        }
        Ok(files)
    }

    fn walk(&self, slot: &Slot, dir: &Path, files: &mut BTreeMap<String, PathBuf>) -> Result<(), String> {
        if !dir.exists() { return Ok(()); }
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_symlink() || name.eq_ignore_ascii_case("cache") || self.private(&entry.path()) || name.to_ascii_lowercase().contains(".romora-backup") { continue; }
            if kind.is_dir() && slot.pattern.is_none() { self.walk(slot, &entry.path(), files)?; }
            if kind.is_file() && slot.pattern.as_ref().is_none_or(|p| matches(p, &name)) {
                let name = entry.path().strip_prefix(&slot.root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                if files.len() >= 9_999 { return Err("A save snapshot contains too many files".into()); }
                // Two declarations matching one file would restore it twice.
                if files.insert(format!("{}/{name}", slot.label), entry.path()).is_some() { return Err("Declared save locations overlap and cannot be archived safely".into()); }
            }
        }
        Ok(())
    }

    /// Puts the game's current save where the port reads it, whatever the file times say.
    /// Replaced files are kept beside the new ones. Returns the files the player brought that
    /// hold no save of this port.
    pub fn restore(&self) -> Result<Vec<String>, String> {
        if self.slots.is_empty() { return Ok(Vec::new()); }
        self.clear_left_behind()?;
        let mut unfit = Vec::new();
        let brought = save_files::next_in(&self.archive, true)?;
        let arrived = save_files::arrived(&self.archive, true)?;
        let contents = if self.archive.exists() { Some(save_files::read(&self.archive)?) } else { None };
        if let Some(contents) = contents {
            // Archives from before this layout numbered their folders; unpacked as they are,
            // the port would start as if there were no save.
            let numbered = !contents.packed && !contents.files.is_empty() && contents.files.iter().all(|(name, _)| name.split_once('/').is_some_and(|(top, _)| top.parse::<usize>().is_ok()));
            if numbered && arrived.is_empty() {
                return Err("This save was made by an older Romora. Start the game once on the device it comes from, or import the save again.".into());
            }
            if !numbered {
                if self.put(contents.files, contents.packed)? == 0 { return Err("The save ZIP holds nothing this port keeps as a save".into()); }
                self.set_baseline()?;
            }
        }
        if !arrived.is_empty() {
            // Into the archive right away, so a failed start can't lose it. A file that isn't
            // for this port changes nothing.
            // The port's folders as they are say where a save from elsewhere goes.
            let known: Vec<String> = self.files()?.into_keys().collect();
            let arrived = match crate::save_match::learned(arrived.iter().map(|(n, _)| n.as_str()), &known) {
                Some((from, to)) => crate::save_match::rebase(arrived, &from, &to),
                None => arrived,
            };
            let held = std::fs::read(&self.archive).ok();
            if self.put(arrived, false)? > 0 {
                // The player chose this file over the progress there was.
                if let Some(held) = held { crate::saves::back_up_beside(self.save_dir()?, &self.archive.file_name().unwrap_or_default().to_string_lossy(), &held)?; }
                self.pack()?;
            }
            else { unfit.extend(brought.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned())); }
            save_files::took(self.save_dir()?)?;
        }
        left_saves::made_right(self.save_dir()?, &self.place())?;
        Ok(unfit)
    }

    /// Returns how many of the files are saves of this port.
    fn put(&self, from: Vec<(String, Vec<u8>)>, packed: bool) -> Result<usize, String> {
        let mut files = Vec::new();
        for (name, bytes) in from {
            let Some(target) = self.target(&name, packed)? else { continue };
            if !self.private(&target) { files.push((target, bytes)); }
        }
        let placed: Vec<PathBuf> = files.iter().map(|(path, _)| path.clone()).collect();
        save_files::place(files, true)?;
        for path in &placed { save_files::hide_tagged(path)?; }
        Ok(placed.len())
    }

    /// Where a file from the archive goes. A ZIP Romora packed only uses the slots' labels; in
    /// another, the declared folder may be deeper in, or missing.
    fn target(&self, name: &str, packed: bool) -> Result<Option<PathBuf>, String> {
        let parts: Vec<&str> = name.split('/').collect();
        let last = parts[parts.len() - 1];
        for start in 0..if packed { 1 } else { parts.len() } {
            for slot in self.slots.iter().filter(|s| s.label.eq_ignore_ascii_case(parts[start])) {
                let rest = &parts[start + 1..];
                if rest.is_empty() {
                    // A loose file named like a folder the port hasn't made yet stays a file in it.
                    if slot.pattern.is_none() && !slot.root.is_dir() && (packed || slot.root.is_file() || slot.label.contains('.')) { return file_in(&slot.root).map(Some); }
                } else if slot.pattern.as_ref().map_or(!slot.root.is_file(), |p| rest.len() == 1 && matches(p, last)) {
                    return relative(&slot.root, &rest.join("/")).map(Some);
                }
            }
        }
        if packed { return Ok(None); }
        let folders = || self.slots.iter().filter(|s| s.pattern.is_none() && !s.root.is_file());
        for slot in folders() {
            if let Some(found) = save_files::existing(&slot.root, name) {
                let rest = found.strip_prefix(&slot.root).map_err(|e| e.to_string())?.to_string_lossy().into_owned();
                return relative(&slot.root, &rest).map(Some);
            }
        }
        if let Some(slot) = self.slots.iter().find(|s| s.pattern.as_ref().is_some_and(|p| matches(p, last))) {
            return relative(&slot.root, last).map(Some);
        }
        let Some(slot) = folders().find(|s| s.label.to_lowercase().contains("save")).or_else(|| folders().next()) else { return Ok(None) };
        relative(&slot.root, name).map(Some)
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

/// The archive folder for a declared one: its last name, numbered when another folder has it.
fn label(known: &mut Vec<(String, String)>, folder: &str) -> String {
    if let Some((_, label)) = known.iter().find(|(f, _)| f == folder) { return label.clone(); }
    let name = folder.rsplit('/').next().unwrap_or_default().trim_matches(['{', '}', '.']);
    let name = if name.is_empty() { "saves" } else { name };
    let taken = |l: &str| known.iter().any(|(_, k)| k.eq_ignore_ascii_case(l));
    let label = std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name}-{n}"))).find(|l| !taken(l)).unwrap_or_default();
    known.push((folder.to_string(), label.clone()));
    label
}

/// A single-file slot, checked like any other target.
fn file_in(file: &Path) -> Result<PathBuf, String> {
    relative(file.parent().ok_or("Invalid save file")?, &file.file_name().unwrap_or_default().to_string_lossy())
}

fn paths_overlap(a: &Path, b: &Path) -> bool {
    let a = a.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    let b = b.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    a == b || a.starts_with(&(b.clone() + "/")) || b.starts_with(&(a + "/"))
}
