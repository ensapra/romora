//! The betas of 0.1.2 could run Android apps in a container inside Romora ("Keep apps inside
//! Romora"), so the saves of those apps are in Romora's own folders. The container is gone;
//! this copies each game's save out of it, once, to the game's backups, where the player can
//! restore it. The container's folders stay until the player clears them in Settings › Library.
//!
//! Nothing else depends on this module: it can go once nobody updates from those betas. Then
//! also drop its two commands and its start in lib.rs, and "Old app container" in the UI.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::bridge::{self, AppFolders, Bridge, Where};
use super::Launcher;
use crate::catalog::{self, SaveLocation, SaveMatching};
use crate::library::{dir_size, GameFile, Library};
use crate::{save_files, saves};

/// What is still to be copied, inside the old container so clearing it leaves nothing behind.
const TODO: &str = "romora-rescue.json";
/// Where a game's save is gathered before it goes to the backups.
const GATHERED: &str = "romora-rescue";

/// Set while saves are being copied: clearing waits for that.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The folders the old container left behind.
#[derive(Debug, Clone)]
struct Old {
    /// Its apps' private folders, and the container's own files.
    private: PathBuf,
    /// What its apps saw as shared storage.
    shared: PathBuf,
}

/// A game played in the container, whose save is to be copied out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Job {
    game: String,
    /// The catalog id of what it played with.
    app: String,
    played: bool,
    /// Unix seconds when a session started whose saves were not collected yet.
    #[serde(default)]
    since: Option<i64>,
}

impl Old {
    fn find(app: &AppHandle) -> Option<Self> {
        if !cfg!(target_os = "android") {
            return None;
        }
        // Tauri gives the documents folder inside the app's folder in shared storage.
        let external = app.path().document_dir().ok()?.parent()?.join("whitebox");
        let old = Self { private: app.path().app_data_dir().ok()?.join("whitebox"), shared: external };
        (old.private.is_dir() || old.shared.is_dir()).then_some(old)
    }

    fn storage(&self) -> PathBuf {
        self.shared.join("storage/emulated/0")
    }

    /// `package`'s own folders, when it was installed in the container.
    fn app(&self, package: &str) -> Option<AppFolders> {
        let data = self.private.join("data/user/0").join(package);
        (!package.is_empty() && data.is_dir()).then(|| AppFolders { files: self.storage().join("Android/data").join(package).join("files"), data })
    }

    /// What is still to be copied, once the first start wrote it down.
    fn noted(&self) -> Option<Vec<Job>> {
        serde_json::from_slice(&std::fs::read(self.private.join(TODO)).ok()?).ok()
    }

    /// What is still to be copied. The first start writes it down from what the player chose and
    /// played by then, so a retry later still knows.
    fn todo(&self, first: impl FnOnce() -> Vec<Job>) -> Result<Vec<Job>, String> {
        if let Some(jobs) = self.noted() {
            return Ok(jobs);
        }
        let jobs = first();
        self.set_todo(&jobs)?;
        Ok(jobs)
    }

    fn set_todo(&self, jobs: &[Job]) -> Result<(), String> {
        save_files::write(&self.private.join(TODO), &serde_json::to_vec(jobs).map_err(|e| e.to_string())?)
    }

    /// Copies `game`'s save to its backups, unless it is the save the game has now. `packages`
    /// are the ids its app may have been installed under. Returns how many files it backed up.
    fn rescue(&self, job: &Job, locations: &[SaveLocation], packages: &[String], game: &GameFile) -> Result<usize, String> {
        let Some(own) = packages.iter().find_map(|p| self.app(p)) else { return Ok(0) };
        let shared = self.storage().join("Romora");
        let at = Where {
            install: Path::new(""),
            program_dir: Path::new(""),
            rom: &game.path,
            system: &game.platform,
            shared: Some(&shared),
            provider: None,
            app_files: Some(&own),
        };
        let mut n = 0;
        for bridge in bridge::folders(locations, "android", &at) {
            n += self.rescue_from(&bridge, job, game)?;
        }
        Ok(n)
    }

    fn rescue_from(&self, bridge: &Bridge, job: &Job, game: &GameFile) -> Result<usize, String> {
        // Where all games share one folder, this game's saves are the ones it has already plus
        // what it wrote in a session nobody collected. With neither, everything there may be its.
        let shares = matches!(bridge.matching, SaveMatching::Changed | SaveMatching::GameFolders);
        if shares && !job.played && job.since.is_none() {
            return Ok(0);
        }
        let since = match job.since {
            Some(t) => UNIX_EPOCH + Duration::from_secs(t.saturating_sub(2).max(0) as u64),
            None if saves::has_save(&game.save_dir) => SystemTime::now(),
            None => UNIX_EPOCH,
        };
        let gathered = self.private.join(GATHERED);
        let _ = std::fs::remove_dir_all(&gathered);
        std::fs::create_dir_all(&gathered).map_err(|e| e.to_string())?;
        // The archive the game has now tells which folders are its own.
        if let Some(archive) = bridge.archive.as_ref().filter(|a| game.save_dir.join(a).is_file()) {
            std::fs::copy(game.save_dir.join(archive), gathered.join(archive)).map_err(|e| e.to_string())?;
        }
        let from = if bridge.matching == SaveMatching::Changed { UNIX_EPOCH } else { since };
        let copied = bridge::collect(bridge, &gathered, &game.path, from).and_then(|_| {
            let mut n = 0;
            for (name, path) in saves::local_files(&gathered) {
                let now = game.save_dir.join(&name);
                let written = || path.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= since);
                if bridge.matching == SaveMatching::Changed && !now.exists() && !written() {
                    continue;
                }
                let bytes = std::fs::read(&path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
                if std::fs::read(&now).ok().as_deref() != Some(bytes.as_slice()) {
                    saves::back_up_beside(&game.save_dir, &name, &bytes)?;
                    n += 1;
                }
            }
            Ok(n)
        });
        let _ = std::fs::remove_dir_all(&gathered);
        copied
    }

    fn clear(&self) -> Result<(), String> {
        for dir in [&self.shared, &self.private] {
            match std::fs::remove_dir_all(dir) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("Could not clear the old app container: {e}")),
                _ => {}
            }
        }
        Ok(())
    }
}

/// On app start: copies out what is still in the container, in the background. What fails is
/// logged and tried again next start.
pub fn start(app: &AppHandle) {
    let Some(old) = Old::find(app) else { return };
    let records = &app.state::<Launcher>().records;
    // Read now: syncing the saves that wait clears `pending_sync`.
    let first = || {
        let job = |(game, app): (String, String)| {
            let record = records.get(&game);
            Job { game, app, played: record.sessions > 0, since: record.pending_sync }
        };
        records.choices().into_iter().map(job).collect()
    };
    let jobs = match old.todo(first) {
        Ok(jobs) if jobs.is_empty() => return,
        Ok(jobs) => jobs,
        Err(e) => return log::warn!("old app container: could not note what to copy: {e}"),
    };
    RUNNING.store(true, Ordering::Release);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut left = Vec::new();
        for job in jobs {
            match rescue(&app, &old, &job).await {
                Ok(0) => {}
                Ok(n) => log::info!("old app container: {n} save files of {} copied to its backups", job.game),
                Err(e) => {
                    log::warn!("old app container: the save of {} could not be copied, trying again next start: {e}", job.game);
                    left.push(job);
                }
            }
        }
        if let Err(e) = old.set_todo(&left) {
            log::warn!("old app container: could not note what was copied: {e}");
        }
        RUNNING.store(false, Ordering::Release);
    });
}

async fn rescue(app: &AppHandle, old: &Old, job: &Job) -> Result<usize, String> {
    let m = catalog::find(&job.app).ok_or("no Addon lists its app")?;
    let lib = app.state::<Library>();
    let game = lib.game_file(&job.game).await?;
    let dirs = crate::apps::app_dirs(&lib);
    let (old, job) = (old.clone(), job.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let recorded = crate::apps::installed_in(&dirs).into_iter().filter(|(_, i)| i.id == m.id).map(|(_, i)| i.package);
        let listed = m.build_for("android").and_then(|b| b.android.as_ref()).map(|a| a.package.clone());
        let packages: Vec<String> = recorded.chain(listed).collect();
        old.rescue(&job, &m.saves, &packages, &game)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Settings › Library: what the old container still takes up.
#[derive(Debug, Default, Serialize)]
pub struct Left {
    pub size: u64,
    /// Games whose save could not be copied out yet.
    pub not_copied: usize,
}

#[tauri::command(async)]
pub fn old_container(app: AppHandle) -> Left {
    let Some(old) = Old::find(&app) else { return Left::default() };
    Left { size: dir_size(&old.private) + dir_size(&old.shared), not_copied: old.noted().map_or(0, |jobs| jobs.len()) }
}

#[tauri::command(async)]
pub fn clear_old_container(app: AppHandle) -> Result<(), String> {
    if RUNNING.load(Ordering::Acquire) {
        return Err("Romora is still copying saves out of it. Try again in a moment.".into());
    }
    Old::find(&app).map_or(Ok(()), |old| old.clear())
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "org.example.emu";

    /// An old container and a game's save folder, in a folder of their own.
    struct Fixture {
        root: PathBuf,
        old: Old,
        game: GameFile,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("romora-rescue-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let old = Old { private: root.join("data/whitebox"), shared: root.join("files/whitebox") };
            std::fs::create_dir_all(old.private.join("data/user/0").join(APP)).unwrap();
            let game = GameFile {
                id: "romm:1".into(),
                title: "Golden Sun".into(),
                platform: "gba".into(),
                sha1: None,
                path: root.join("roms/Golden Sun.gba"),
                downloaded: true,
                save_dir: root.join("saves/gba/Golden Sun"),
                ra_id: None,
                igdb: None,
            };
            std::fs::create_dir_all(&game.save_dir).unwrap();
            Self { root, old, game }
        }

        fn write(&self, path: PathBuf, bytes: &[u8], at: i64) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(at as u64)).unwrap();
        }

        fn app_file(&self, path: &str) -> PathBuf {
            self.old.storage().join("Android/data").join(APP).join("files").join(path)
        }

        fn rescue(&self, job: &Job, loc: &SaveLocation) -> usize {
            self.old.rescue(job, std::slice::from_ref(loc), &["org.example.other".into(), APP.into()], &self.game).unwrap()
        }

        /// The contents of every backup of the game's save `name`.
        fn backups(&self, name: &str) -> Vec<PathBuf> {
            let dir = self.game.save_dir.join(saves::LOCAL_BACKUPS).join(name);
            std::fs::read_dir(dir).map(|e| e.flatten().map(|e| e.path()).collect()).unwrap_or_default()
        }

        fn backup_names(&self) -> Vec<String> {
            let dir = self.game.save_dir.join(saves::LOCAL_BACKUPS);
            let mut names: Vec<String> = std::fs::read_dir(dir).map(|e| e.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
            names.sort();
            names
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn job(since: Option<i64>) -> Job {
        Job { game: "romm:1".into(), app: "x--emu".into(), played: true, since }
    }

    fn loc(path: &str, matching: SaveMatching) -> SaveLocation {
        SaveLocation { platform: "android".into(), path: path.into(), matching, layout: Some("emu".into()), ..Default::default() }
    }

    #[test]
    fn a_save_from_the_apps_own_folder_becomes_a_backup() {
        let f = Fixture::new("rom");
        f.write(f.app_file("saves/Golden Sun.sav"), b"progress", 1_000);
        f.write(f.app_file("saves/Other Game.sav"), b"not this one", 1_000);
        std::fs::write(f.game.save_dir.join("Golden Sun.sav"), b"older").unwrap();
        let loc = loc("{app_files}/saves", SaveMatching::Rom);
        assert_eq!(f.rescue(&job(None), &loc), 1);
        let backups = f.backups("Golden Sun.sav");
        assert_eq!(backups.len(), 1);
        assert_eq!(std::fs::read(&backups[0]).unwrap(), b"progress");
        assert_eq!(f.backup_names(), ["Golden Sun.sav"]);
        // The save the game has now, and the one in the container, stay as they are.
        assert_eq!(std::fs::read(f.game.save_dir.join("Golden Sun.sav")).unwrap(), b"older");
        assert!(f.app_file("saves/Golden Sun.sav").exists());
        assert!(!f.old.private.join(GATHERED).exists());
        // A retry adds no second copy.
        f.rescue(&job(None), &loc);
        assert_eq!(f.backups("Golden Sun.sav").len(), 1);
    }

    #[test]
    fn a_save_the_game_already_has_is_left_alone() {
        let f = Fixture::new("same");
        f.write(f.old.private.join("data/user/0").join(APP).join("files/Golden Sun.srm"), b"same", 1_000);
        std::fs::write(f.game.save_dir.join("Golden Sun.srm"), b"same").unwrap();
        assert_eq!(f.rescue(&job(None), &loc("{app_data}/files", SaveMatching::Rom)), 0);
        assert!(f.backup_names().is_empty());
    }

    #[test]
    fn a_ports_folder_in_the_containers_storage_is_found() {
        let f = Fixture::new("tree");
        f.write(f.old.storage().join("Port/saves/slot1/file.bin"), b"progress", 1_000);
        assert_eq!(f.rescue(&job(None), &loc("{storage}/Port/saves", SaveMatching::Tree)), 1);
        let backup = &f.backups("emu.romora-saves.zip")[0];
        let files = save_files::read(backup).unwrap().files;
        assert_eq!(files, [("slot1/file.bin".to_string(), b"progress".to_vec())]);
    }

    #[test]
    fn only_this_games_folders_are_copied_where_games_share_one() {
        let f = Fixture::new("folders");
        let shared = loc("{app_files}/SAVEDATA", SaveMatching::GameFolders);
        f.write(f.app_file("SAVEDATA/MINE1/DATA.BIN"), b"mine, newer", 2_000);
        f.write(f.app_file("SAVEDATA/OTHER/DATA.BIN"), b"another game", 1_000);
        let earlier = f.root.join("earlier/MINE1/DATA.BIN");
        f.write(earlier.clone(), b"mine", 500);
        save_files::pack(&[("MINE1/DATA.BIN".to_string(), earlier)].into(), &f.game.save_dir.join("emu.romora-saves.zip")).unwrap();
        assert_eq!(f.rescue(&job(None), &shared), 1);
        let files = save_files::read(&f.backups("emu.romora-saves.zip")[0]).unwrap().files;
        assert_eq!(files, [("MINE1/DATA.BIN".to_string(), b"mine, newer".to_vec())]);
    }

    #[test]
    fn a_session_nobody_collected_is_copied_with_what_it_wrote() {
        let f = Fixture::new("pending");
        let shared = loc("{app_files}/saves", SaveMatching::Changed);
        f.write(f.app_file("saves/POKEMON.sav"), b"this session", 5_000);
        f.write(f.app_file("saves/ZELDA.sav"), b"another game", 1_000);
        // Never played here: nothing tells whose they are.
        assert_eq!(f.rescue(&Job { played: false, ..job(None) }, &shared), 0);
        assert_eq!(f.rescue(&job(Some(5_001)), &shared), 1);
        assert_eq!(f.backup_names(), ["POKEMON.sav"]);
    }

    #[test]
    fn a_game_whose_app_was_never_in_the_container_has_nothing_to_copy() {
        let f = Fixture::new("elsewhere");
        f.write(f.old.storage().join("Port/saves/file.bin"), b"x", 1_000);
        let n = f.old.rescue(&job(None), &[loc("{storage}/Port/saves", SaveMatching::Tree)], &["org.example.other".into()], &f.game).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn what_failed_is_tried_again_and_clearing_removes_everything() {
        let f = Fixture::new("todo");
        let (a, b) = (job(Some(7)), Job { game: "romm:2".into(), ..job(None) });
        assert_eq!(f.old.todo(|| vec![a.clone(), b.clone()]).unwrap(), [a.clone(), b]);
        f.old.set_todo(std::slice::from_ref(&a)).unwrap();
        assert_eq!(f.old.todo(|| panic!("asked again")).unwrap(), [a]);
        f.old.set_todo(&[]).unwrap();
        assert!(f.old.todo(|| panic!("asked again")).unwrap().is_empty(), "once");
        f.write(f.old.storage().join("x"), b"x", 1);
        f.old.clear().unwrap();
        assert!(!f.old.private.exists() && !f.old.shared.exists());
        f.old.clear().unwrap();
    }
}
