//! Favourites: the ports and emulators the player gave a ★, kept on this device. Ratings come
//! from the Addons' sources, not from Romora.

use crate::locks::MutexExt;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::options::{self, Mine};
use crate::secrets::SecretStore;

pub const OWNER: &str = "ensapra";
pub const REPO: &str = "romora";

/// Earlier versions could sign in with GitHub to sync settings. Nothing uses that sign-in any
/// more and nothing in Romora can sign out of it, so its token is deleted. When the secret store
/// refuses, `github.json` stays and the next start tries again.
pub fn forget_github(config_dir: &Path, secrets: &dyn SecretStore) {
    let _ = std::fs::remove_file(config_dir.join("settings-sync.json"));
    let signed_in = config_dir.join("github.json");
    if !signed_in.is_file() {
        return;
    }
    match secrets.delete("github") {
        Ok(()) => drop(std::fs::remove_file(&signed_in)),
        Err(e) => log::warn!("Could not delete the old GitHub sign-in: {e}"),
    }
}

pub struct Favourites {
    config_dir: PathBuf,
    /// The player's own ★ choices, kept on this device.
    picks: Mutex<Picks>,
}

impl Favourites {
    pub fn new(app: &tauri::AppHandle) -> Self {
        use tauri::Manager;
        let config_dir = app.path().app_config_dir().expect("config dir");
        let picks = Picks::load(&config_dir);
        Self { config_dir, picks: Mutex::new(picks) }
    }

    fn save_picks(&self, picks: &Picks) -> Result<(), String> {
        std::fs::create_dir_all(&self.config_dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(picks).map_err(|e| e.to_string())?;
        let tmp = self.config_dir.join("picks.json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, self.config_dir.join("picks.json")).map_err(|e| e.to_string())
    }

    /// The ids with a ★.
    fn favourites(&self) -> HashSet<String> {
        self.picks.locked().favourites.iter().filter(|(_, c)| c.on).map(|(id, _)| id.clone()).collect()
    }
}

/// Milliseconds since 1970.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// One ★ choice; `on: false` once it was taken away again.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub on: bool,
    /// When it was made, in milliseconds since 1970.
    #[serde(default)]
    pub at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Picks {
    #[serde(default)]
    pub favourites: BTreeMap<String, Choice>,
}

impl Picks {
    fn load(dir: &Path) -> Self {
        if let Some(p) = std::fs::read_to_string(dir.join("picks.json")).ok().and_then(|t| serde_json::from_str(&t).ok()) {
            return p;
        }
        // Earlier versions kept a list of favourites in favourites.json.
        let favourites = std::fs::read_to_string(dir.join("favourites.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|id| (id, Choice { on: true, at: 0 }))
            .collect();
        Self { favourites }
    }
}

// ---------------------------------------------------------------------------
// Commands

/// Ways to play a game on this device, best first: the player's favourites, then the
/// sources' own ratings.
#[tauri::command]
pub async fn play_options(
    favourites: State<'_, Favourites>,
    library: State<'_, crate::library::Library>,
    platform: String,
    title: String,
    sha1: Option<String>,
    game_id: Option<String>,
) -> Result<Vec<options::PlayOption>, String> {
    // The game's IGDB id (from RomM) finds ports listed under another title.
    let igdb = match game_id {
        Some(id) => library.game_file(&id).await.ok().and_then(|g| g.igdb),
        None => None,
    };
    Ok(ranked(&favourites, options::Game { platform, title, sha1, igdb }))
}

/// Every way to play `game` on this device, best first. Used by the info panel, the
/// download picker and the launcher, so all three agree on what "recommended" means.
pub fn ranked(favourites: &Favourites, game: options::Game) -> Vec<options::PlayOption> {
    let catalog = crate::catalog::all();
    let settings = crate::settings::Settings::default();
    let platform = crate::catalog::current_platform();
    let mine = Mine { favourites: favourites.favourites() };
    options::for_game(&game, &catalog, &mine, &settings, platform)
}

/// Marks a recomp or emulator as a favourite, or not.
#[tauri::command]
pub fn set_favourite(favourites: State<'_, Favourites>, id: String, favourite: bool) -> Result<(), String> {
    if !crate::catalog::all().iter().any(|m| m.id == id) {
        return Err(format!("{id} is not in the catalog"));
    }
    let mut picks = favourites.picks.locked();
    picks.favourites.insert(id, Choice { on: favourite, at: now_ms() });
    favourites.save_picks(&picks)
}

/// The player's ★ choices.
#[tauri::command]
pub fn favourite_choices(favourites: State<'_, Favourites>) -> BTreeMap<String, Choice> {
    favourites.picks.locked().favourites.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_github_sign_in_is_deleted() {
        let dir = std::env::temp_dir().join(format!("romora-ghforget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["github.json", "settings-sync.json", "picks.json"] {
            std::fs::write(dir.join(f), "{}").unwrap();
        }
        let store = crate::secrets::MemoryStore::default();
        store.set("github", "gho_secret").unwrap();
        store.set("romm", "kept").unwrap();
        forget_github(&dir, &store);
        assert_eq!(store.get("github").unwrap(), None);
        assert_eq!(store.get("romm").unwrap().as_deref(), Some("kept"));
        assert!(!dir.join("github.json").exists() && !dir.join("settings-sync.json").exists());
        assert!(dir.join("picks.json").exists(), "favourites stay");
        std::fs::remove_dir_all(dir).ok();
    }
}
