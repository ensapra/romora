//! Two-way save sync through a game's own commands. The game exports its saves as one
//! archive into the game's Romora save folder, where save sync carries it to and from RomM
//! like any save file; before the next session the archive is imported again, on this or
//! any other device.
//!
//! `.handoff-<name>.json` beside it (hidden, so never uploaded) remembers which archive the
//! game last had, so nothing is imported twice and an unchanged export isn't a new save.
//! Before an import replaces the saves, the game's current saves are exported into
//! `.romora/handoff-backups/` first: the only copy is never lost. Uninstalling a game takes its
//! saves with it, so what it had is only trusted for the install that had it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::archive;
use super::command::{Access, Call, Outcome, Runner};
use super::manifest::Saves;
use crate::launcher::unplaced::{self, Asks};

const BACKUPS_KEPT: usize = 10;

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    /// Fingerprint of the archive the game's saves match.
    digest: Option<String>,
    /// What `saves.info` answered right after that, to skip unneeded exports.
    info: Option<serde_json::Value>,
    /// The install that had them (see [`GameSaves::install`]).
    #[serde(default)]
    install: Option<i64>,
}

enum Export {
    Written,
    Nothing,
    Busy,
}

/// What collecting the saves after a session did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collected {
    /// The archive in the save folder is new.
    Changed,
    /// Nothing new to store.
    Unchanged,
    /// The game is still running (Android can't always tell): try again once it has closed.
    Busy,
}

/// What giving the game its saves before a session did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restored {
    /// It has them already, or there are none to give.
    NotNeeded,
    Imported,
    /// They went in over saves Romora had never seen, which are in the backups now.
    ImportedOverUnseen,
    /// The game kept the newer saves it has, which are in the save folder now: the next sync asks
    /// the player which to keep.
    Asks,
}

/// One game's saves through Handoff.
#[derive(Debug, Clone)]
pub struct GameSaves {
    pub saves: Saves,
    /// The game's Romora save folder.
    pub dir: PathBuf,
    /// Archive name without `.zip`, the same on every device that shares the archive.
    pub name: String,
    pub rom: Option<PathBuf>,
    pub game: Option<String>,
    /// Name players see, for messages.
    pub label: String,
    /// When the game's present install began (unix milliseconds), where Romora can tell.
    pub install: Option<i64>,
    /// The game may keep its saves outside its install, where uninstalling it leaves them (a
    /// computer; Android deletes them): only the game itself can say whether they are gone.
    pub outlive_install: bool,
}

/// The archive's file name for a catalog entry: one for every platform when the game says
/// its archive works everywhere (`same_on_all`), else one per platform.
pub fn archive_name(catalog_id: &str, saves: &Saves) -> String {
    let id: String = catalog_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    if saves.same_on_all { format!("{id}.handoff") } else { format!("{id}.{}.handoff", super::manifest::os_key()) }
}

impl GameSaves {
    pub fn archive(&self) -> PathBuf {
        self.dir.join(format!("{}.zip", self.name))
    }

    fn state_path(&self) -> PathBuf {
        self.dir.join(format!(".{}.json", self.name))
    }

    /// Whether the game still holds the save of a playthrough it left, and this one has none to
    /// import over it: a game can't be told to forget its saves.
    pub fn starts_from_another_playthrough(&self) -> Result<bool, String> {
        Ok(!self.archive().is_file() && crate::left_saves::Left::at(&self.dir, &self.name)?.is_some())
    }

    fn state(&self) -> State {
        std::fs::read(self.state_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// Whether the game was installed anew since `state` was noted: its saves are gone, and any it
    /// has now are ones it started by itself. An older Romora didn't note the install; then when
    /// it noted the rest says whether that was before.
    fn started_over(&self, state: &State) -> bool {
        let Some(install) = self.install else { return false };
        match state.install {
            Some(noted) => noted != install,
            None if state.digest.is_none() => false,
            None => {
                let noted = self.state_path().metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
                noted.is_some_and(|t| (t.as_millis() as i64) < install)
            }
        }
    }

    /// Whether the game still has the saves `state` says. Asked of the game itself once when an
    /// older Romora noted them, whose files may have been copied (and dated) since.
    fn still_has_them(&self, runner: &dyn Runner, state: &mut State) -> Result<bool, String> {
        if self.started_over(state) {
            return Ok(false);
        }
        if self.install.is_none() || state.install.is_some() {
            return Ok(true);
        }
        let temp = self.temp("check");
        let found = self.export_to(runner, &temp);
        let _ = std::fs::remove_file(&temp);
        match found {
            Ok(Export::Nothing) => return Ok(false),
            Ok(Export::Written) => {
                state.install = self.install;
                self.save_state(state)?;
            }
            // No answer now: asked again next time.
            Ok(Export::Busy) | Err(_) => {}
        }
        Ok(true)
    }

    fn save_state(&self, state: &State) -> Result<(), String> {
        let bytes = serde_json::to_vec(state).map_err(|e| e.to_string())?;
        std::fs::write(self.state_path(), bytes).map_err(|e| format!("Could not record the save state: {e}"))
    }

    fn call<'c>(&'c self, command: &'c [String], file: Option<(&'c Path, Access)>) -> Call<'c> {
        Call { command, file, rom: self.rom.as_deref(), game: self.game.as_deref() }
    }

    fn explain(&self, what: &str, outcome: Outcome) -> String {
        match outcome {
            Outcome::Busy => format!("{} is still open (maybe in the background). Close it, then try again.", self.label),
            Outcome::Denied => format!("{} didn't allow Romora to {what}. Allow it when {} asks, then try again.", self.label, self.label),
            Outcome::Unsupported => format!("{} can't {what} in this version.", self.label),
            Outcome::BadFile(e) => format!("{} refused the saves: {e}", self.label),
            Outcome::Failed(e) => format!("{} could not {what}: {e}", self.label),
            Outcome::Missing(_) | Outcome::Done(_) | Outcome::Nothing => format!("{} gave an unexpected answer to {what}", self.label),
        }
    }

    /// Exports the game's current saves into `to`.
    fn export_to(&self, runner: &dyn Runner, to: &Path) -> Result<Export, String> {
        let _ = std::fs::remove_file(to);
        let outcome = runner.run(&self.call(&self.saves.export, Some((to, Access::Write))))?;
        let written = matches!(outcome, Outcome::Done(_)) && to.metadata().map(|m| m.len()).unwrap_or(0) > 0;
        if !written {
            let _ = std::fs::remove_file(to);
        }
        match outcome {
            Outcome::Done(_) if written => Ok(Export::Written),
            // Some games answer "done" without writing anything when they have no saves.
            Outcome::Done(_) | Outcome::Nothing => Ok(Export::Nothing),
            Outcome::Busy => Ok(Export::Busy),
            other => Err(self.explain("export its saves", other)),
        }
    }

    fn temp(&self, what: &str) -> PathBuf {
        self.dir.join(format!(".{}.{what}.tmp", self.name))
    }

    /// Before playing: gives the game the archive in its save folder (from RomM or another
    /// session) unless it already has it. Saves the game made since that Romora never collected
    /// are only replaced when the player isn't asked (`asks`, see `launcher::unplaced`).
    pub fn restore(&self, runner: &dyn Runner, asks: Asks) -> Result<Restored, String> {
        let archive = self.archive();
        if !archive.is_file() {
            return Ok(Restored::NotNeeded);
        }
        let digest = archive::check(&archive).map_err(|e| format!("The saves for {} were not restored: {e}", self.label))?;
        let mut state = self.state();
        if state.digest.as_deref() == Some(digest.as_str()) {
            if self.outlive_install && self.started_over(&state) {
                if let Some(done) = self.went_on(runner, &digest, &mut state, asks)? {
                    return Ok(done);
                }
            } else if self.still_has_them(runner, &mut state)? {
                crate::left_saves::made_right(&self.dir, &self.name)?;
                return Ok(Restored::NotNeeded);
            }
        }
        let unseen = self.backup(runner)?.is_some_and(|had| state.digest.as_ref() != Some(&had) && had != digest);
        match runner.run(&self.call(&self.saves.import, Some((&archive, Access::Read))))? {
            Outcome::Done(_) => {}
            other => return Err(self.explain("restore its saves", other)),
        }
        state.digest = Some(digest);
        state.install = self.install;
        state.info = self.info(runner);
        self.save_state(&state)?;
        crate::left_saves::made_right(&self.dir, &self.name)?;
        Ok(if unseen { Restored::ImportedOverUnseen } else { Restored::Imported })
    }

    /// The game was installed anew where its saves may have stayed. None: it has none, or ones the
    /// archive (`digest`) replaces. Else it has the archive's, or newer ones the player is asked about.
    fn went_on(&self, runner: &dyn Runner, digest: &str, state: &mut State, asks: Asks) -> Result<Option<Restored>, String> {
        let temp = self.temp("check");
        let has = match self.export_to(runner, &temp)? {
            Export::Nothing => return Ok(None),
            Export::Busy => return Err(self.explain("restore its saves", Outcome::Busy)),
            Export::Written => archive::check(&temp),
        };
        let result = has.map_err(|e| format!("{} exported saves Romora can't use: {e}", self.label)).and_then(|has| {
            let newer = has != digest;
            if newer {
                let bytes = std::fs::read(&temp).map_err(|e| format!("Could not read the saves: {e}"))?;
                if !unplaced::settle(&self.dir, &format!("{}.zip", self.name), &bytes, asks)? {
                    return Ok(None);
                }
                std::fs::rename(&temp, self.archive()).map_err(|e| format!("Could not store the saves: {e}"))?;
            }
            state.digest = Some(has);
            state.install = self.install;
            state.info = self.info(runner);
            self.save_state(state)?;
            crate::left_saves::made_right(&self.dir, &self.name)?;
            Ok(Some(if newer { Restored::Asks } else { Restored::NotNeeded }))
        });
        let _ = std::fs::remove_file(&temp);
        result
    }

    /// Keeps the saves the game has now, before an import replaces them. Returns their
    /// fingerprint, when it has any.
    fn backup(&self, runner: &dyn Runner) -> Result<Option<String>, String> {
        let dir = self.dir.join(".romora").join("handoff-backups");
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let to = dir.join(format!("{}-{stamp}.zip", self.name));
        match self.export_to(runner, &to).map_err(|e| format!("{e} Romora keeps a copy before restoring, so nothing was changed."))? {
            Export::Written => {}
            Export::Nothing => return Ok(None),
            Export::Busy => return Err(self.explain("restore its saves", Outcome::Busy)),
        }
        let had = archive::check(&to).ok();
        let mut old: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{}-", self.name)))).collect())
            .unwrap_or_default();
        old.sort();
        while old.len() > BACKUPS_KEPT {
            let _ = std::fs::remove_file(old.remove(0));
        }
        Ok(had)
    }

    fn info(&self, runner: &dyn Runner) -> Option<serde_json::Value> {
        let command = self.saves.info.as_ref()?;
        match runner.run(&self.call(command, None)) {
            Ok(Outcome::Done(text)) => serde_json::from_str(text.trim()).ok(),
            _ => None,
        }
    }

    /// After playing: exports the saves into the save folder when they changed, for save
    /// sync to upload. An archive there that this install never had isn't what they go on from:
    /// it is only replaced when `asks` allows it (see `launcher::unplaced`).
    pub fn collect(&self, runner: &dyn Runner, asks: Asks) -> Result<Collected, String> {
        let archive = self.archive();
        let mut state = self.state();
        let started_over = self.started_over(&state);
        let info = self.info(runner);
        if info.is_some() && info == state.info && archive.is_file() && !started_over {
            return Ok(Collected::Unchanged);
        }
        let temp = self.temp("export");
        match self.export_to(runner, &temp)? {
            Export::Written => {}
            Export::Nothing => return Ok(Collected::Unchanged),
            Export::Busy => return Ok(Collected::Busy),
        }
        let digest = match archive::check(&temp) {
            Ok(d) => d,
            Err(e) => {
                let _ = std::fs::remove_file(&temp);
                return Err(format!("{} exported saves Romora can't use: {e}", self.label));
            }
        };
        let same = state.digest.as_deref() == Some(digest.as_str());
        // Nothing saved since the playthrough it left: that save isn't this one's.
        let left_behind = same && self.starts_from_another_playthrough()?;
        let held = if !same && archive.is_file() { archive::check(&archive).ok() } else { None };
        let changed = !left_behind && if archive.is_file() { !same && held.as_ref() != Some(&digest) } else { true };
        if changed && archive.is_file() && (started_over || held != state.digest) {
            let bytes = std::fs::read(&temp).map_err(|e| format!("Could not read the saves: {e}"))?;
            let name = format!("{}.zip", self.name);
            let replace = unplaced::settle(&self.dir, &name, &bytes, asks);
            if !matches!(replace, Ok(true)) {
                let _ = std::fs::remove_file(&temp);
                // The state stays too, so the archive goes in before the next session.
                return replace.map(|_| Collected::Unchanged);
            }
        }
        if changed {
            std::fs::rename(&temp, &archive).map_err(|e| format!("Could not store the saves: {e}"))?;
        } else {
            let _ = std::fs::remove_file(&temp);
        }
        state.digest = Some(digest);
        state.install = self.install;
        state.info = info;
        self.save_state(&state)?;
        if changed {
            crate::left_saves::made_right(&self.dir, &self.name)?;
        }
        Ok(if changed { Collected::Changed } else { Collected::Unchanged })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handoff::archive::tests::write_zip;
    use std::cell::RefCell;

    /// A game whose saves are a list of (name, bytes), exported and imported as a ZIP.
    #[derive(Default)]
    struct FakeGame {
        saves: RefCell<Vec<(String, Vec<u8>)>>,
        calls: RefCell<Vec<String>>,
        running: std::cell::Cell<bool>,
    }

    impl Runner for FakeGame {
        fn run(&self, call: &Call) -> Result<Outcome, String> {
            let verb = call.command[0].clone();
            self.calls.borrow_mut().push(verb.clone());
            if self.running.get() {
                return Ok(Outcome::Busy);
            }
            match verb.as_str() {
                "--export" => {
                    let saves = self.saves.borrow();
                    if saves.is_empty() {
                        return Ok(Outcome::Nothing);
                    }
                    let files: Vec<(&str, &[u8])> = saves.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
                    write_zip(call.file.unwrap().0, &files);
                    Ok(Outcome::Done(String::new()))
                }
                "--import" => {
                    let mut zip = zip::ZipArchive::new(std::fs::File::open(call.file.unwrap().0).unwrap()).unwrap();
                    let mut saves = Vec::new();
                    for i in 0..zip.len() {
                        let mut e = zip.by_index(i).unwrap();
                        let mut bytes = Vec::new();
                        std::io::Read::read_to_end(&mut e, &mut bytes).unwrap();
                        saves.push((e.name().unwrap().into_owned(), bytes));
                    }
                    *self.saves.borrow_mut() = saves;
                    Ok(Outcome::Done(String::new()))
                }
                _ => Ok(Outcome::Unsupported),
            }
        }
    }

    fn saves() -> Saves {
        Saves { export: vec!["--export".into(), "{file}".into()], import: vec!["--import".into(), "{file}".into()], info: None, same_on_all: true, per_game: false }
    }

    fn never() -> Asks<'static> {
        &|_, _| panic!("nothing to ask")
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("romora-handoff-saves-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn saves_travel_out_and_back_without_repeating_work() {
        let dir = temp("round");
        let s = saves();
        let g = GameSaves { name: archive_name("dusk light", &s), saves: s, dir: dir.clone(), rom: None, game: None, label: "Dusklight".into(), install: None, outlive_install: false };
        assert_eq!(g.archive(), dir.join("dusk_light.handoff.zip"));
        let game = FakeGame::default();
        // No saves yet: nothing to collect, nothing to restore.
        assert_eq!(g.collect(&game, never()).unwrap(), Collected::Unchanged);
        assert_eq!(g.restore(&game, never()).unwrap(), Restored::NotNeeded);
        game.saves.borrow_mut().push(("0/slot.sav".into(), b"level 1".to_vec()));
        assert_eq!(g.collect(&game, never()).unwrap(), Collected::Changed);
        // Same saves again: no new archive, and the game already has this one.
        assert_eq!(g.collect(&game, never()).unwrap(), Collected::Unchanged);
        assert_eq!(g.restore(&game, never()).unwrap(), Restored::NotNeeded);
        // Another device's newer archive arrives through RomM: imported once, after a backup.
        write_zip(&g.archive(), &[("0/slot.sav", b"level 9")]);
        assert_eq!(g.restore(&game, never()).unwrap(), Restored::Imported);
        assert_eq!(game.saves.borrow()[0].1, b"level 9");
        assert_eq!(g.restore(&game, never()).unwrap(), Restored::NotNeeded);
        let backups: Vec<_> = std::fs::read_dir(dir.join(".romora/handoff-backups")).unwrap().collect();
        assert_eq!(backups.len(), 1);
        // Hidden state and temporary files never sit where sync would upload them.
        let visible: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
        assert_eq!(visible, ["dusk_light.handoff.zip"]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_save_of_a_playthrough_left_is_not_taken_for_the_new_one() {
        let dir = temp("left");
        let s = saves();
        let g = GameSaves { name: archive_name("x", &s), saves: s, dir: dir.clone(), rom: None, game: None, label: "X".into(), install: None, outlive_install: false };
        let game = FakeGame::default();
        game.saves.borrow_mut().push(("a.sav".into(), b"first".to_vec()));
        assert_eq!(g.collect(&game, never()).unwrap(), Collected::Changed);
        // The game switches to an empty playthrough; the port can't be told to forget its save.
        crate::left_saves::note(&dir).unwrap();
        std::fs::remove_file(g.archive()).unwrap();
        assert!(g.starts_from_another_playthrough().unwrap());
        assert_eq!(g.collect(&game, never()).unwrap(), Collected::Unchanged);
        assert!(!g.archive().exists());
        // A game started anew in it is the new playthrough's.
        game.saves.borrow_mut()[0].1 = b"second".to_vec();
        assert_eq!(g.collect(&game, never()).unwrap(), Collected::Changed);
        assert!(!g.starts_from_another_playthrough().unwrap());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_reinstalled_game_gets_its_saves_back() {
        // Noted by this Romora, or by an older one before or (its files copied) after the reinstall.
        for noted in ["install", "older", "older, copied"] {
            let dir = temp("again");
            let s = saves();
            let mut g = GameSaves { name: archive_name("x", &s), saves: s, dir: dir.clone(), rom: None, game: None, label: "X".into(), install: Some(1000), outlive_install: false };
            let game = FakeGame::default();
            game.saves.borrow_mut().push(("a.sav".into(), b"good".to_vec()));
            if noted != "install" { g.install = None; }
            assert_eq!(g.collect(&game, never()).unwrap(), Collected::Changed);
            g.install = Some(1000);
            assert_eq!(g.restore(&game, never()).unwrap(), Restored::NotNeeded, "{noted}: the same install still has them");
            if noted != "install" {
                std::fs::write(g.state_path(), serde_json::to_vec(&State { install: None, ..g.state() }).unwrap()).unwrap();
            }
            // Uninstalled outside Romora and installed again: it has nothing.
            game.saves.borrow_mut().clear();
            g.install = Some(if noted == "older" { i64::MAX } else { 2000 });
            assert_eq!(g.restore(&game, never()).unwrap(), Restored::Imported, "{noted}");
            assert_eq!(game.saves.borrow()[0].1, b"good", "{noted}");
            assert_eq!(g.restore(&game, never()).unwrap(), Restored::NotNeeded, "{noted}: once");
            std::fs::remove_dir_all(dir).ok();
        }
    }

    #[test]
    fn a_new_game_in_a_reinstalled_copy_never_replaces_the_archive() {
        let dir = temp("fresh");
        let s = saves();
        let mut g = GameSaves { name: archive_name("x", &s), saves: s, dir: dir.clone(), rom: None, game: None, label: "X".into(), install: Some(1000), outlive_install: false };
        let game = FakeGame::default();
        game.saves.borrow_mut().push(("a.sav".into(), b"good".to_vec()));
        g.collect(&game, never()).unwrap();
        let good = std::fs::read(g.archive()).unwrap();
        g.install = Some(2000);
        game.saves.borrow_mut()[0].1 = b"new game".to_vec();
        assert_eq!(g.collect(&game, &|_, _| Ok(false)).unwrap(), Collected::Unchanged);
        assert_eq!(std::fs::read(g.archive()).unwrap(), good);
        // Before the next session the archive goes in; the new game is in the backups.
        assert_eq!(g.restore(&game, never()).unwrap(), Restored::ImportedOverUnseen);
        assert_eq!(game.saves.borrow()[0].1, b"good");
        // An archive that came while the game was open isn't what it went on from either.
        write_zip(&g.archive(), &[("a.sav", b"another device")]);
        assert_eq!(g.collect(&game, never()).unwrap(), Collected::Unchanged, "nothing new against it");
        game.saves.borrow_mut()[0].1 = b"played".to_vec();
        assert_eq!(g.collect(&game, &|_, _| Ok(true)).unwrap(), Collected::Changed, "the player is asked");
        assert_eq!(g.collect(&game, never()).unwrap(), Collected::Unchanged);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn saves_that_outlived_an_uninstall_are_not_replaced_by_the_older_archive() {
        for (now, asked) in [("good", None), ("progress", Some(true)), ("progress", Some(false)), ("", None)] {
            let dir = temp("outlived");
            let s = saves();
            let mut g = GameSaves { name: archive_name("x", &s), saves: s, dir: dir.clone(), rom: None, game: None, label: "X".into(), install: Some(1000), outlive_install: true };
            let game = FakeGame::default();
            game.saves.borrow_mut().push(("a.sav".into(), b"good".to_vec()));
            g.collect(&game, never()).unwrap();
            // Played without Romora (or not collected), uninstalled in Romora and installed again.
            g.install = Some(2000);
            game.saves.borrow_mut().clear();
            if !now.is_empty() { game.saves.borrow_mut().push(("a.sav".into(), now.as_bytes().to_vec())); }
            let asks = |_: &str, _: &[u8]| Ok(asked.expect("nothing to ask"));
            let restored = g.restore(&game, &asks).unwrap();
            let has = game.saves.borrow()[0].1.clone();
            match (now, asked) {
                ("good", _) => assert_eq!(restored, Restored::NotNeeded),
                ("", _) => assert_eq!((restored, has.as_slice()), (Restored::Imported, &b"good"[..])),
                (_, Some(true)) => {
                    assert_eq!((restored, has.as_slice()), (Restored::Asks, &b"progress"[..]), "the game keeps it until the player chose");
                    assert_eq!(g.collect(&game, never()).unwrap(), Collected::Unchanged, "it is in the save folder");
                }
                _ => assert_eq!((restored, has.as_slice()), (Restored::ImportedOverUnseen, &b"good"[..]), "the player is told"),
            }
            assert_eq!(g.restore(&game, never()).unwrap(), Restored::NotNeeded, "once");
            std::fs::remove_dir_all(dir).ok();
        }
    }

    #[test]
    fn a_game_still_running_is_retried_later_and_nothing_changes() {
        let dir = temp("busy");
        let s = saves();
        let g = GameSaves { saves: s, dir: dir.clone(), name: "x.handoff".into(), rom: None, game: None, label: "X".into(), install: None, outlive_install: false };
        let game = FakeGame::default();
        game.saves.borrow_mut().push(("a.sav".into(), b"1".to_vec()));
        game.running.set(true);
        assert_eq!(g.collect(&game, never()).unwrap(), Collected::Busy);
        assert!(!g.archive().exists());
        // A restore never goes ahead without its backup.
        write_zip(&g.archive(), &[("a.sav", b"2")]);
        assert!(g.restore(&game, never()).unwrap_err().contains("still open"));
        game.running.set(false);
        assert_eq!(g.restore(&game, never()).unwrap(), Restored::ImportedOverUnseen);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_broken_archive_is_never_imported() {
        let dir = temp("broken");
        let s = saves();
        let g = GameSaves { saves: s, dir: dir.clone(), name: "x.handoff".into(), rom: None, game: None, label: "X".into(), install: None, outlive_install: false };
        std::fs::write(g.archive(), b"not a zip").unwrap();
        let game = FakeGame::default();
        assert!(g.restore(&game, never()).is_err());
        assert!(game.calls.borrow().is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn platform_specific_archives_are_kept_apart() {
        let mut s = saves();
        s.same_on_all = false;
        assert_eq!(archive_name("emu", &s), format!("emu.{}.handoff", crate::handoff::manifest::os_key()));
    }
}
