//! Finds a game's save inside whatever the player has: a ZIP or folder of any name, with
//! folders missing, extra or named for another program. What a save holds decides, never its
//! file name.
//!
//! Three things tell where the files go, first to last: the save the program already has (its
//! folders are the right ones), the entry's `save_shape`, and the folders the program declares.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::catalog::{Kind, Manifest, SaveShape};
use crate::library::GameFile;
use crate::save_files::{self, ARCHIVE};
use crate::wildcard::wildcard;

pub type Files = Vec<(String, Vec<u8>)>;

/// Where a save's files start in someone's ZIP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// Below this folder ("" when they are at the top).
    At(String),
    /// In several folders, such as two players' saves: which one is the player's to say.
    Several,
    Nowhere,
}

fn join(folder: &str, rest: &str) -> String {
    match (folder.is_empty(), rest.is_empty()) {
        (true, _) => rest.to_string(),
        (_, true) => folder.to_string(),
        _ => format!("{folder}/{rest}"),
    }
}

/// Whether the folder `path` is, or ends with, `end`.
fn ends_with(path: &str, end: &str) -> bool {
    let (path, end) = (path.to_lowercase(), end.to_lowercase());
    !end.is_empty() && (path == end || path.ends_with(&format!("/{end}")))
}

/// Finds the files `shape` describes among `names`.
pub fn find<'a>(names: impl IntoIterator<Item = &'a str>, shape: &SaveShape) -> Found {
    let patterns: Vec<Vec<&str>> = shape.files.iter().map(|p| p.split('/').collect()).collect();
    let mut bases = BTreeSet::new();
    for name in names {
        let parts: Vec<&str> = name.split('/').collect();
        for pattern in &patterns {
            let Some(at) = parts.len().checked_sub(pattern.len()) else { continue };
            if pattern.iter().zip(&parts[at..]).all(|(p, part)| wildcard(p, part)) {
                bases.insert(parts[..at].join("/"));
            }
        }
    }
    if bases.len() > 1 {
        // A program's whole data folder: the save is in the folder made for this game.
        let own = |b: &String| ends_with(b, &shape.folder) || shape.same_as.iter().any(|s| ends_with(b, &s.folder) || ends_with(b, &format!("{}/0", s.folder)));
        let named: BTreeSet<String> = bases.iter().filter(|b| own(b)).cloned().collect();
        if !named.is_empty() {
            bases = named;
        }
    }
    let first = bases.pop_first();
    match (first, bases.is_empty()) {
        (None, _) => Found::Nowhere,
        (Some(base), true) => Found::At(base),
        _ => Found::Several,
    }
}

/// The files below `from`, below `to` instead.
pub fn rebase(files: Files, from: &str, to: &str) -> Files {
    if from == to {
        return files;
    }
    let above = if from.is_empty() { String::new() } else { format!("{from}/") };
    files.into_iter().filter_map(|(name, bytes)| Some((join(to, name.strip_prefix(&above)?), bytes))).collect()
}

/// Numbers differ between slots of one save (`slot_00`, `slot_01`).
fn same_kind(name: &str) -> String {
    name.to_lowercase().chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect()
}

/// Whether a folder is named by an id a program makes for a user or a device.
fn is_id(name: &str) -> bool {
    let hex = name.len() >= 12 && name.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    hex || name.len() >= 5 && name.bytes().all(|b| b.is_ascii_digit())
}

/// Whether the folder `from` is another save beside `to` (a second slot or profile), so its
/// files belong in a folder of their own.
fn beside(from: &str, to: &str) -> bool {
    let split = |p: &str| p.rsplit_once('/').map_or((String::new(), p.to_string()), |(above, last)| (above.to_string(), last.to_string()));
    let ((above, name), (home, own)) = (split(from), split(to));
    if from.is_empty() || name.eq_ignore_ascii_case(&own) || is_id(&name) && is_id(&own) {
        return false;
    }
    let alike = name.chars().zip(own.chars()).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count() >= 3 || same_kind(&name) == same_kind(&own);
    alike || ends_with(&above, home.rsplit('/').next().unwrap_or_default())
}

/// How `names` line up with the files the program already has (`known`): the folder they are
/// below, and the one they belong below. None when nothing, or nothing certain, matches.
pub fn learned<'a>(names: impl IntoIterator<Item = &'a str>, known: &[String]) -> Option<(String, String)> {
    let names: Vec<&str> = names.into_iter().collect();
    // The very same files first, then other slots of the same save.
    let (from, to) = lined_up(&names, known, &|n| n.to_lowercase()).or_else(|| lined_up(&names, known, &same_kind))?;
    (!beside(&from, &to)).then_some((from, to))
}

fn lined_up(names: &[&str], known: &[String], as_seen: &dyn Fn(&str) -> String) -> Option<(String, String)> {
    let seen: Vec<(Vec<&str>, Vec<String>)> = known.iter().map(|k| (k.split('/').collect(), k.split('/').map(as_seen).collect())).collect();
    let mut pairs = BTreeSet::new();
    for name in names {
        let parts: Vec<&str> = name.split('/').collect();
        let tail: Vec<String> = parts.iter().map(|p| as_seen(p)).collect();
        // A folder and a file at least: many programs have a file called `save`.
        for start in 0..parts.len().saturating_sub(1) {
            let above: BTreeSet<String> = seen.iter().filter(|(_, k)| k.ends_with(&tail[start..])).map(|(own, k)| own[..k.len() - (tail.len() - start)].join("/")).collect();
            if above.len() > 1 {
                return None;
            }
            if let Some(to) = above.into_iter().next() {
                pairs.insert((parts[..start].join("/"), to));
                break;
            }
        }
    }
    (pairs.len() == 1).then(|| pairs.pop_first()).flatten()
}

/// The archive a program keeps this game's save in, and where in it the game's files go.
#[derive(Debug, Clone)]
pub struct Wants {
    pub archive: String,
    pub shape: SaveShape,
    /// The folder in the archive the files `shape` finds belong below.
    pub folder: String,
}

/// What `m` wants for a game, when the catalog says how its save looks: its own `save_shape`
/// (a port), or that of a port of the same game whose saves are the same files.
pub fn wants(catalog: &[Manifest], m: &Manifest, platform: &str, game: &crate::options::Game) -> Option<Wants> {
    let own = crate::launcher::save_location(&m.saves, platform, &game.platform);
    if m.kind == Kind::Port {
        let shape = m.save_shape.clone()?;
        let archive = own.and_then(crate::launcher::archive_name).unwrap_or_else(|| format!("{}{ARCHIVE}", crate::text::id_file_name(&m.id)));
        return Some(Wants { archive, folder: shape.folder.clone(), shape });
    }
    let own = own?;
    let layout = own.layout.as_deref()?;
    let archive = crate::launcher::archive_name(own)?;
    catalog.iter().filter(|p| p.kind == Kind::Port && crate::options::plays(p, game)).find_map(|p| {
        let shape = p.save_shape.clone()?;
        let folder = shape.same_as.iter().find(|s| s.layout == layout)?.folder.clone();
        Some(Wants { archive: archive.clone(), folder, shape })
    })
}

/// How a game is known to the catalog.
pub fn game_of(game: &GameFile) -> crate::options::Game {
    crate::options::Game { platform: game.platform.clone(), title: game.title.clone(), sha1: game.sha1.clone(), igdb: game.igdb }
}

/// The files of `contents` as `wants`' archive holds them. `known`: the files it has now.
fn fitted(files: Files, wants: &Wants, known: &[String]) -> Result<Files, Found> {
    let names = || files.iter().map(|(n, _)| n.as_str());
    let base = match find(names(), &wants.shape) {
        Found::At(base) => (base, wants.folder.clone()),
        // The program may have changed how it keeps them since the entry was written.
        other => learned(names(), known).ok_or(other)?,
    };
    Ok(rebase(files, &base.0, &base.1))
}

fn names_in(archive: &Path) -> Vec<String> {
    save_files::read(archive).map(|c| c.files.into_iter().map(|(n, _)| n).collect()).unwrap_or_default()
}

/// What [`bring_in`] did.
#[derive(Debug, Default, PartialEq)]
pub struct Brought {
    /// The file the save came from.
    pub from: Option<String>,
    /// It came from another program's archive.
    pub shared: bool,
    /// A file that holds no save for this program: it stays where it is.
    pub unfit: Option<String>,
}

/// Before the program's archive is put in place: makes it hold the save to play with. That is
/// the file the player brought (when it is settled that it goes in), else a newer save of
/// another program that keeps the same files. The archive as it was goes to the backups; the
/// file the save came from is never changed.
pub fn bring_in(saves_root: &Path, save_dir: &Path, wants: &Wants) -> Result<Brought, String> {
    let archive = save_dir.join(&wants.archive);
    let known = names_in(&archive);
    let mut waiting = save_files::next_in(&archive, true)?;
    let chosen = save_files::has_chosen(save_dir);
    // A loose file says nothing about folders: the program's own rules place it.
    if waiting.iter().any(|p| !save_files::is_zip(p)) {
        return Ok(Brought::default());
    }
    let mut unfit = None;
    while let Some(path) = waiting.pop() {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let fits = save_files::read(&path).ok().and_then(|c| fitted(c.files, wants, &known).ok());
        let Some(files) = fits else {
            unfit.get_or_insert(name);
            continue;
        };
        // A save the player picked is the current one from now on, however old it is.
        let at = if chosen { None } else { path.metadata().and_then(|m| m.modified()).ok() };
        put_in(save_dir, &archive, files, at)?;
        save_files::took(save_dir)?;
        return Ok(Brought { from: Some(name), ..Default::default() });
    }
    if unfit.is_some() {
        save_files::took(save_dir)?;
    }
    let shared = match newer_elsewhere(saves_root, save_dir, wants) {
        Some(other) if other.settled => {
            let made = std::time::UNIX_EPOCH + std::time::Duration::from_secs(other.at.max(0) as u64);
            // The same save, so made when the other one was: it isn't brought back as a newer one.
            put_in(save_dir, &archive, other.files, Some(made))?;
            save_files::join(save_dir, &[&wants.archive, &other.name])?;
            Some(other.name)
        }
        _ => None,
    };
    Ok(Brought { shared: shared.is_some(), unfit: unfit.filter(|_| shared.is_none()), from: shared })
}

/// A newer save of another program that keeps the same files.
struct Elsewhere {
    name: String,
    at: i64,
    files: Files,
    /// It goes in without asking: there is no other progress, or it continues this one.
    settled: bool,
}

fn newer_elsewhere(saves_root: &Path, save_dir: &Path, wants: &Wants) -> Option<Elsewhere> {
    let archive = save_dir.join(&wants.archive);
    let archives: Vec<PathBuf> = std::fs::read_dir(save_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(ARCHIVE) && !n.to_string_lossy().starts_with('.')))
        .collect();
    let times = crate::saves::made_at(saves_root, &archives);
    let own = times.get(&archive).copied();
    let mut others: Vec<(&PathBuf, i64)> = times.iter().filter(|(p, at)| **p != archive && own.is_none_or(|own| **at > own)).map(|(p, at)| (p, *at)).collect();
    others.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    let has: BTreeMap<String, Vec<u8>> = save_files::read(&archive).map(|c| c.files.into_iter().collect()).unwrap_or_default();
    others.into_iter().find_map(|(path, at)| {
        let contents = save_files::read(path).ok()?;
        let Found::At(base) = find(contents.files.iter().map(|(n, _)| n.as_str()), &wants.shape) else { return None };
        let files = rebase(contents.files, &base, &wants.folder);
        let name = path.file_name()?.to_string_lossy().into_owned();
        if save_files::is_skipped(path) || files.iter().all(|(n, b)| has.get(n) == Some(b)) {
            return None;
        }
        let settled = !archive.exists() || save_files::are_joined(save_dir, &[&wants.archive, &name]);
        Some(Elsewhere { name, at, files, settled })
    })
}

/// A save the player has that the next start wouldn't use without being told to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Candidate {
    pub file_name: String,
    /// When it was made (Unix seconds).
    pub saved_at: i64,
    pub fits: Fits,
}

/// Saves only the player can choose between.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Unused {
    /// Newest first.
    pub files: Vec<Candidate>,
    /// When the progress the program has now was saved; None when it has none.
    pub current_at: Option<i64>,
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn candidates(saves_root: &Path, files: Vec<(PathBuf, Fits)>) -> Vec<Candidate> {
    let paths: Vec<PathBuf> = files.iter().map(|(p, _)| p.clone()).collect();
    let times = crate::saves::made_at(saves_root, &paths);
    let mut out: Vec<Candidate> = files.into_iter().map(|(p, fits)| Candidate { file_name: name_of(&p), saved_at: times.get(&p).copied().unwrap_or(0), fits }).collect();
    out.sort_by_key(|c| std::cmp::Reverse(c.saved_at));
    out
}

/// For a program that keeps a game's save in `archive`: what the player has to choose. Only
/// when a save that wasn't used competes with progress, several could be the one, or the only
/// one there is can't be used. `loose`: it also takes files that aren't ZIPs.
pub fn undecided(saves_root: &Path, archive: &Path, loose: bool, wants: Option<&Wants>, declared: &[String]) -> Option<Unused> {
    let dir = archive.parent()?;
    if save_files::has_chosen(dir) {
        return None;
    }
    let mut waiting: Vec<(PathBuf, Fits)> = save_files::pending(archive, loose).ok()?.into_iter().map(|p| { let f = fits(&p, Some(archive), wants, declared); (p, f) }).collect();
    let elsewhere = wants.and_then(|w| newer_elsewhere(saves_root, dir, w));
    if !archive.exists() {
        let usable = waiting.iter().filter(|(_, f)| *f != Fits::No).count();
        let several = waiting.iter().filter(|(p, f)| *f == Fits::Yes && save_files::is_zip(p)).count() > 1;
        // Loose files may be parts of one save: they go in together.
        if waiting.is_empty() || usable == 0 && elsewhere.is_some() || usable > 0 && !several {
            return None;
        }
        if several {
            waiting.retain(|(p, f)| *f == Fits::Yes && save_files::is_zip(p));
        }
        return Some(Unused { files: candidates(saves_root, waiting), current_at: None });
    }
    waiting.retain(|(p, f)| *f != Fits::No && !already_in(p, archive, wants));
    if let Some(other) = elsewhere.filter(|o| !o.settled) {
        waiting.push((dir.join(other.name), Fits::Yes));
    }
    let current_at = crate::saves::made_at(saves_root, &[archive.to_path_buf()]).into_values().next();
    (!waiting.is_empty()).then(|| Unused { files: candidates(saves_root, waiting), current_at })
}

/// Whether the archive already holds what is in `path`.
fn already_in(path: &Path, archive: &Path, wants: Option<&Wants>) -> bool {
    let (Ok(has), true) = (save_files::read(archive), save_files::is_zip(path)) else { return false };
    let known: Vec<String> = has.files.iter().map(|(n, _)| n.clone()).collect();
    let Ok(files) = save_files::read(path).map(|c| c.files) else { return false };
    let files = match (wants, learned(files.iter().map(|(n, _)| n.as_str()), &known)) {
        (Some(wants), _) => fitted(files, wants, &known).unwrap_or_default(),
        (None, Some((from, to))) => rebase(files, &from, &to),
        (None, None) => files,
    };
    let has: BTreeMap<String, Vec<u8>> = has.files.into_iter().collect();
    !files.is_empty() && files.iter().all(|(n, b)| has.get(n) == Some(b))
}

/// For an emulator that reads one file named like the game: a newer save beside its own, or
/// several that could be it. `reads`: whether it can use a file with this extension.
pub fn undecided_file(saves_root: &Path, dir: &Path, rom: &Path, reads: &dyn Fn(&str) -> bool) -> Option<Unused> {
    let stem = rom.file_stem()?.to_string_lossy().to_lowercase();
    let all = save_files::others(dir);
    let (own, mut strays): (Vec<PathBuf>, Vec<PathBuf>) = all.into_iter().partition(|p| crate::saves::is_games_own(p, &stem));
    strays.retain(|p| crate::saves::holds_save_for(p, rom, reads) && !save_files::is_skipped(p));
    let own_at = crate::saves::made_at(saves_root, &own).into_values().max();
    if let Some(at) = own_at {
        // Before anything was noted, what lies beside the save is history.
        let new = save_files::new_since(dir)?;
        let same: Vec<Vec<u8>> = own.iter().filter_map(|p| std::fs::read(p).ok()).collect();
        strays.retain(|p| new.contains(p) && !std::fs::read(p).is_ok_and(|b| same.contains(&b)));
        let mut files = candidates(saves_root, strays.into_iter().map(|p| (p, Fits::Yes)).collect());
        files.retain(|c| c.saved_at > at);
        return (!files.is_empty()).then_some(Unused { files, current_at: Some(at) });
    }
    (strays.len() > 1).then(|| Unused { files: candidates(saves_root, strays.into_iter().map(|p| (p, Fits::Yes)).collect()), current_at: None })
}

/// Puts `files`, a save from `made`, over those in `archive`, which goes to the backups first.
fn put_in(save_dir: &Path, archive: &Path, files: Files, made: Option<std::time::SystemTime>) -> Result<(), String> {
    let mut all: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    if archive.exists() {
        let name = archive.file_name().unwrap_or_default().to_string_lossy();
        let bytes = std::fs::read(archive).map_err(|e| format!("Could not read {name}: {e}"))?;
        crate::saves::back_up_beside(save_dir, &name, &bytes)?;
        all.extend(save_files::read(archive)?.files);
    }
    all.extend(files);
    save_files::pack_bytes(&all, archive)?;
    if let Some(made) = made {
        let _ = std::fs::File::options().write(true).open(archive).and_then(|f| f.set_modified(made));
    }
    Ok(())
}

/// Whether the player's file is a save for the program that would get it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fits {
    Yes,
    /// Nothing says how the program's saves look.
    Unsure,
    No,
}

/// Whether the ZIP or file at `path` fits a program that keeps its saves in `archive`.
/// `declared`: the save folders and files the program names itself.
pub fn fits(path: &Path, archive: Option<&Path>, wants: Option<&Wants>, declared: &[String]) -> Fits {
    let known = archive.map(names_in).unwrap_or_default();
    let names: Vec<String> = match save_files::is_zip(path) {
        true => match save_files::names(path) {
            Ok(names) if !names.is_empty() => names,
            _ => return Fits::No,
        },
        false => vec![save_files::untagged(&path.file_name().unwrap_or_default().to_string_lossy())],
    };
    let all = || names.iter().map(String::as_str);
    if learned(all(), &known).is_some() {
        return Fits::Yes;
    }
    if let Some(wants) = wants.filter(|_| save_files::is_zip(path)) {
        return match find(all(), &wants.shape) {
            Found::At(_) => Fits::Yes,
            Found::Several => Fits::Unsure,
            Found::Nowhere => Fits::No,
        };
    }
    match names.iter().any(|n| names_declared(n, declared)) {
        true => Fits::Yes,
        false => Fits::Unsure,
    }
}

/// Whether `name` is in a folder, or is a file, the program declares its saves in
/// (`{data}/saves`, `{data}/cards/*.gci`).
fn names_declared(name: &str, declared: &[String]) -> bool {
    let parts: Vec<&str> = name.split('/').collect();
    declared.iter().any(|d| {
        let d = d.replace('\\', "/");
        let last = d.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string();
        if last.is_empty() || last.contains('{') {
            return false;
        }
        match last.contains('*') || last.contains('.') {
            true => wildcard(&last, parts[parts.len() - 1]),
            false => parts[..parts.len() - 1].iter().any(|p| p.eq_ignore_ascii_case(&last)),
        }
    })
}

/// The save folders a port's setup profile names, as its source lists them, and the program's
/// own `location` when it isn't named anew on every device.
pub fn declared(m: &Manifest, location: Option<&str>) -> Vec<String> {
    let location = location.filter(|l| !l.ends_with("/*")).map(str::to_string);
    let list = m.profile.as_ref().and_then(|p| p.get("saves")).and_then(|s| s.as_array());
    list.into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).chain(location).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::SameSaves;

    const USER: &str = "5a3c9e1f0b7d24680000000000000001";
    const TITLE: &str = "0400486024DEC000";

    fn shape() -> SaveShape {
        SaveShape {
            files: vec!["slot_*/progress.sav".into()],
            folder: format!("save/{USER}"),
            same_as: vec![SameSaves { layout: "switch-saves".into(), folder: TITLE.into() }],
        }
    }

    fn port() -> Wants {
        Wants { archive: "longshot.romora-saves.zip".into(), folder: shape().folder, shape: shape() }
    }

    fn emulator() -> Wants {
        Wants { archive: "switch-saves.romora-saves.zip".into(), folder: TITLE.into(), shape: shape() }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-match-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn zip(path: &Path, prefix: &str, save: &[u8]) {
        let names = ["account.sav", "slot_00/progress.sav", "slot_00/caption.sav"].map(|n| join(prefix, n));
        std::fs::write(path, save_files::wrap(&names.iter().map(|n| (n.as_str(), save)).collect::<Vec<_>>())).unwrap();
    }

    fn at(path: &Path, seconds: u64) {
        std::fs::File::options().write(true).open(path).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds)).unwrap();
    }

    fn holds(archive: &Path, name: &str) -> Option<Vec<u8>> {
        save_files::read(archive).unwrap().files.into_iter().find(|(n, _)| n == name).map(|(_, b)| b)
    }

    #[test]
    fn a_save_is_found_whatever_folders_it_is_in() {
        for prefix in ["", USER, &format!("save/{USER}"), "save", &format!("{TITLE}/0"), TITLE, &format!("backup/nand/user/save/0000000000000000/ABCDEF0123456789ABCDEF0123456789/{TITLE}"), "My saves"] {
            for (wants, belongs) in [(port(), format!("save/{USER}")), (emulator(), TITLE.to_string())] {
                let dir = tmp("folders");
                // No name matters, not even one that says nothing.
                let file = dir.join("whatever (1).ZIP");
                zip(&file, prefix, b"mine");
                assert_eq!(fits(&file, None, Some(&wants), &[]), Fits::Yes);
                let before = std::fs::read(&file).unwrap();
                assert_eq!(bring_in(&dir, &dir, &wants).unwrap().from.as_deref(), Some("whatever (1).ZIP"));
                let archive = dir.join(&wants.archive);
                assert_eq!(holds(&archive, &format!("{belongs}/slot_00/progress.sav")).as_deref(), Some(&b"mine"[..]), "{prefix:?}");
                assert_eq!(holds(&archive, &format!("{belongs}/account.sav")).as_deref(), Some(&b"mine"[..]));
                assert_eq!(std::fs::read(&file).unwrap(), before, "the player's own file stays as it is");
                assert_eq!(bring_in(&dir, &dir, &wants).unwrap(), Brought::default(), "used once");
                std::fs::remove_dir_all(dir).ok();
            }
        }
    }

    #[test]
    fn a_zip_without_a_save_changes_nothing() {
        let dir = tmp("unfit");
        std::fs::write(dir.join("photos.zip"), save_files::wrap(&[("a/holiday.jpg", b"x")])).unwrap();
        assert_eq!(fits(&dir.join("photos.zip"), None, Some(&port()), &[]), Fits::No);
        assert_eq!(bring_in(&dir, &dir, &port()).unwrap().unfit.as_deref(), Some("photos.zip"));
        assert!(!dir.join("longshot.romora-saves.zip").exists() && dir.join("photos.zip").exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn two_players_saves_are_never_guessed_between() {
        let names = ["a/slot_00/progress.sav", "b/slot_00/progress.sav"];
        assert_eq!(find(names, &shape()), Found::Several);
        // An emulator's whole folder: the one made for this game.
        let own = format!("user/{TITLE}/slot_00/progress.sav");
        assert_eq!(find(["user/01007EF00011E000/slot_00/progress.sav", own.as_str()], &shape()), Found::At(format!("user/{TITLE}")));
    }

    #[test]
    fn the_same_save_goes_both_ways_between_programs() {
        let dir = tmp("share");
        let (longshot, switch) = (dir.join(port().archive), dir.join(emulator().archive));
        let pack = |archive: &Path, folder: &str, save: &[u8], when: u64| {
            let mut all: BTreeMap<String, Vec<u8>> = [(format!("{folder}/slot_00/progress.sav"), save.to_vec())].into();
            if archive == longshot {
                all.insert("save/other.txt".into(), b"port's own".to_vec());
            }
            save_files::pack_bytes(&all, archive).unwrap();
            at(archive, when);
        };
        let (in_port, in_emu) = (format!("save/{USER}/slot_00/progress.sav"), format!("{TITLE}/slot_00/progress.sav"));
        pack(&longshot, &format!("save/{USER}"), b"one", 1_000);
        assert!(bring_in(&dir, &dir, &emulator()).unwrap().shared);
        assert_eq!(holds(&switch, &in_emu).unwrap(), b"one");
        // Nothing new either way.
        assert_eq!(bring_in(&dir, &dir, &port()).unwrap(), Brought::default());
        assert_eq!(bring_in(&dir, &dir, &emulator()).unwrap(), Brought::default());
        // Played on in the emulator, then back in the port, which keeps its own other files.
        pack(&switch, TITLE, b"two", 2_000);
        assert!(bring_in(&dir, &dir, &port()).unwrap().shared);
        assert_eq!(holds(&longshot, &in_port).unwrap(), b"two");
        assert_eq!(holds(&longshot, "save/other.txt").unwrap(), b"port's own");
        // An older save never replaces a newer one.
        pack(&switch, TITLE, b"old", 500);
        assert_eq!(bring_in(&dir, &dir, &port()).unwrap(), Brought::default());
        assert_eq!(holds(&longshot, &in_port).unwrap(), b"two");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn progress_is_never_replaced_without_asking() {
        let dir = tmp("asks");
        let archive = dir.join(port().archive);
        let ask = || undecided(&dir, &archive, true, Some(&port()), &[]);
        let names = |u: Option<Unused>| u.map(|u| (u.files.into_iter().map(|c| c.file_name).collect::<Vec<_>>(), u.current_at));
        // One save and no progress: nothing to ask.
        zip(&dir.join("first.zip"), "", b"first");
        assert_eq!(ask(), None);
        bring_in(&dir, &dir, &port()).unwrap();
        at(&archive, 1_000);
        assert_eq!(ask(), None, "it is in use");
        // The same save again under another name is no other save.
        zip(&dir.join("copy.zip"), USER, b"first");
        assert_eq!(ask(), None);
        // Another one beside the progress.
        zip(&dir.join("second.zip"), TITLE, b"second");
        at(&dir.join("second.zip"), 2_000);
        let before = std::fs::read(&archive).unwrap();
        assert_eq!(names(ask()).unwrap().0, ["second.zip"]);
        assert_eq!(bring_in(&dir, &dir, &port()).unwrap(), Brought::default());
        assert_eq!(std::fs::read(&archive).unwrap(), before);
        // "Keep current progress" is remembered, until the file changes.
        save_files::skip(&dir, &["second.zip".into()]).unwrap();
        assert_eq!(ask(), None);
        zip(&dir.join("second.zip"), TITLE, b"third");
        assert!(ask().is_some());
        // "Use this save": the old progress goes to the backups.
        save_files::choose(&dir, "second.zip").unwrap();
        assert_eq!(ask(), None);
        assert_eq!(bring_in(&dir, &dir, &port()).unwrap().from.as_deref(), Some("second.zip"));
        assert_eq!(holds(&archive, &format!("save/{USER}/slot_00/progress.sav")).unwrap(), b"third");
        assert!(crate::saves::backed_up_beside(&dir, &port().archive, &before));
        assert_eq!(ask(), None);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn without_progress_only_a_tie_or_a_useless_file_is_asked_about() {
        let dir = tmp("tie");
        let archive = dir.join(port().archive);
        let ask = || undecided(&dir, &archive, true, Some(&port()), &[]);
        std::fs::write(dir.join("photos.zip"), save_files::wrap(&[("a/holiday.jpg", b"x")])).unwrap();
        assert_eq!(ask().unwrap().files[0].fits, Fits::No);
        zip(&dir.join("a.zip"), "", b"a");
        assert_eq!(ask(), None, "the clear match");
        zip(&dir.join("b.zip"), "", b"b");
        let tie = ask().unwrap();
        assert!(tie.files.len() == 2 && tie.current_at.is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn two_programs_with_their_own_progress_are_asked_about_once() {
        let dir = tmp("two-programs");
        let (longshot, switch) = (dir.join(port().archive), dir.join(emulator().archive));
        zip(&longshot, &format!("save/{USER}"), b"port");
        zip(&switch, TITLE, b"emulator");
        at(&longshot, 1_000);
        at(&switch, 2_000);
        let ask = || undecided(&dir, &longshot, true, Some(&port()), &[]);
        let name = format!("save/{USER}/slot_00/progress.sav");
        assert_eq!(ask().unwrap().files[0].file_name, emulator().archive);
        assert_eq!(bring_in(&dir, &dir, &port()).unwrap(), Brought::default(), "unanswered: the progress stays");
        assert_eq!(holds(&longshot, &name).unwrap(), b"port");
        save_files::join(&dir, &[&port().archive, &emulator().archive]).unwrap();
        assert_eq!(ask(), None);
        assert!(bring_in(&dir, &dir, &port()).unwrap().shared);
        assert_eq!(holds(&longshot, &name).unwrap(), b"emulator");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_save_the_player_picked_is_not_undone_by_a_newer_one_elsewhere() {
        let dir = tmp("picked");
        let (longshot, switch) = (dir.join(port().archive), dir.join(emulator().archive));
        let name = format!("save/{USER}/slot_00/progress.sav");
        zip(&switch, TITLE, b"emulator");
        assert!(bring_in(&dir, &dir, &port()).unwrap().shared);
        zip(&dir.join("old.zip"), "", b"old");
        at(&dir.join("old.zip"), 1_000);
        save_files::choose(&dir, "old.zip").unwrap();
        for _ in 0..2 {
            bring_in(&dir, &dir, &port()).unwrap();
            assert_eq!(holds(&longshot, &name).unwrap(), b"old");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn an_emulators_single_file_is_found_under_any_name() {
        let rom = Path::new("/roms/gba/Game.gba");
        let reads = |ext: &str| ext.eq_ignore_ascii_case("sav");
        let dir = tmp("single");
        let ask = || undecided_file(&dir, &dir, rom, &reads);
        std::fs::write(dir.join("notes.txt"), b"hello").unwrap();
        std::fs::write(dir.join("backup from my old phone.sav"), b"one").unwrap();
        assert_eq!(ask(), None);
        assert!(crate::saves::name_for_emulator(&dir, rom, "sav", &reads).unwrap());
        assert_eq!(std::fs::read(dir.join("Game.sav")).unwrap(), b"one");
        assert!(dir.join("backup from my old phone.sav").exists(), "a copy; the original stays");
        save_files::note(&dir, &save_files::others(&dir)).unwrap();
        assert_eq!(ask(), None);
        // A newer one arrives beside the progress; an older one isn't worth a question.
        at(&dir.join("Game.sav"), 5_000);
        std::fs::write(dir.join("other.sav"), b"two").unwrap();
        at(&dir.join("other.sav"), 1);
        assert_eq!(ask(), None);
        std::fs::write(dir.join("new.sav"), b"three").unwrap();
        assert_eq!(ask().unwrap().files[0].file_name, "new.sav");
        save_files::skip(&dir, &["new.sav".into()]).unwrap();
        assert_eq!(ask(), None);
        std::fs::remove_dir_all(dir).ok();
        // Two that could both be it, and no save yet.
        let dir = tmp("single-tie");
        std::fs::write(dir.join("a.sav"), b"a").unwrap();
        std::fs::write(dir.join("b.sav"), b"b").unwrap();
        assert!(!crate::saves::name_for_emulator(&dir, rom, "sav", &reads).unwrap());
        assert_eq!(undecided_file(&dir, &dir, rom, &reads).unwrap().files.len(), 2);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_catalog_moves_ocarina_between_longshot_and_the_switch_emulators() {
        let entries: Vec<Manifest> = serde_json::from_str(include_str!("../../addons/romora/entries.json")).unwrap();
        let game = |platform: &str, title: &str| crate::options::Game { platform: platform.into(), title: title.into(), sha1: None, igdb: None };
        let oot = game("switch-2", "The Legend of Zelda: Ocarina of Time");
        let of = |id: &str, game: &crate::options::Game| wants(&entries, entries.iter().find(|m| m.id == id).unwrap(), "linux-x86_64", game);
        let own = of("longshot", &oot).unwrap();
        assert_eq!((own.archive.as_str(), own.folder), ("longshot.romora-saves.zip", format!("save/{USER}")));
        for id in ["eglantine", "lichii"] {
            let w = of(id, &oot).unwrap();
            assert_eq!((w.archive.as_str(), w.folder.as_str()), ("switch-saves.romora-saves.zip", TITLE));
            // Another Zelda keeps files with the same names; they are not this game's.
            assert!(of(id, &game("switch-2", "The Legend of Zelda: Breath of the Wild")).is_none());
        }
        assert!(entries.iter().filter_map(|m| m.save_shape.as_ref()).all(SaveShape::is_valid));
    }

    #[test]
    fn the_folders_a_program_has_say_where_a_save_goes() {
        let known = vec!["saves/ABC/slot_00/data.bin".to_string(), "saves/ABC/slot_01/data.bin".into()];
        let to = |name: &str| learned([name], &known);
        assert_eq!(to("slot_07/data.bin"), Some((String::new(), "saves/ABC".into())), "another slot of the same save");
        assert_eq!(to("backup/XYZ/slot_00/data.bin"), Some(("backup/XYZ".into(), "saves/ABC".into())));
        assert_eq!(to("saves/ABC/slot_00/data.bin"), Some((String::new(), String::new())));
        assert_eq!(to("data.bin"), None, "a file name alone proves nothing");
        assert_eq!(to("photos/holiday.jpg"), None);
        // Another slot or profile is no other copy of this one; another user's id is.
        assert_eq!(learned(["saves/B/slot_00/data.bin"], &known), None);
        assert_eq!(learned(["user-9/s/x"], &["saves/user-1/s/x".to_string()]), None);
        let (mine, theirs) = ("0123456789abcdef", "fedcba9876543210");
        assert_eq!(learned([format!("saves/{theirs}/s/x").as_str()], &[format!("saves/{mine}/s/x")]), Some((format!("saves/{theirs}"), format!("saves/{mine}"))));
        let two = ["a/s/x".to_string(), "b/s/x".into()];
        assert_eq!(learned(["s/x"], &two), None, "either could be meant");
    }

    #[test]
    fn declared_folders_and_files_are_recognised() {
        let declared = ["{data}/saves".to_string(), "{data}/cards/*.gci".into(), "{install}".into()];
        assert!(names_declared("backup/saves/x", &declared));
        assert!(names_declared("zelda.gci", &declared));
        assert!(!names_declared("saves", &declared));
        assert!(!names_declared("photo.jpg", &declared));
    }
}
