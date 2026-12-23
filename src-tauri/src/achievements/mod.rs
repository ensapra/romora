//! RetroAchievements: the player's optional sign-in, finding each game's achievement set,
//! showing their progress, and noting what they unlocked after playing.
//!
//! The sign-in (user name, web API key, and the login token emulators use) stays in its own
//! file in the app's config folder, never in the synced settings. Emulators get it through
//! `autosetup::achievements` when a game starts.
//!
//! - `api`: the RetroAchievements Web API and emulator login
//! - `consoles`: platform slug → RetroAchievements console and hashing method
//! - `hash`: ROM hashes as RetroAchievements makes them
//! - `matching`: finding a game in a console's list by hash or title

mod api;
mod consoles;
mod hash;
mod matching;

use crate::locks::MutexExt;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

#[cfg(not(target_os = "android"))]
use crate::autosetup::achievements::Login;
use crate::library::{GameFile, Library};

pub use api::Progress;

const ACCOUNT_FILE: &str = "retroachievements.json";
/// How long a console's game list (with hashes) is used before asking again.
const LIST_MAX_AGE: i64 = 7 * 24 * 3600;
/// How long a game's progress is shown before asking again.
const PROGRESS_MAX_AGE: Duration = Duration::from_secs(120);

#[derive(Clone, Serialize, Deserialize)]
struct Account {
    user: String,
    api_key: String,
    /// Login token for emulators, when the player gave their password once.
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    login_time: i64,
}

/// Where a game's achievement set was found, remembered so ROMs are hashed once.
#[derive(Clone, Serialize, Deserialize)]
struct Match {
    /// The ROM file's size and change time when matched; a new download matches again.
    stamp: String,
    game: Option<u64>,
    by: String,
    at: i64,
}

#[derive(Serialize, Deserialize)]
struct CachedList {
    fetched: i64,
    games: Vec<api::ListedGame>,
}

pub struct Achievements {
    config_dir: PathBuf,
    cache_dir: PathBuf,
    account: Mutex<Option<Account>>,
    matches: Mutex<BTreeMap<String, Match>>,
    progress: Mutex<HashMap<u64, (Instant, Progress)>>,
}

impl Achievements {
    pub fn new(app: &AppHandle) -> Self {
        let paths = app.path();
        let config_dir = paths.app_config_dir().expect("config dir");
        let cache_dir = paths.app_cache_dir().expect("cache dir").join("achievements");
        let account = read_json(&config_dir.join(ACCOUNT_FILE));
        let matches = read_json(&cache_dir.join("matches.json")).unwrap_or_default();
        Self { config_dir, cache_dir, account: Mutex::new(account), matches: Mutex::new(matches), progress: Mutex::default() }
    }

    fn account(&self) -> Option<Account> {
        self.account.locked().clone()
    }

    fn save_account(&self, account: Option<Account>) -> Result<(), String> {
        let path = self.config_dir.join(ACCOUNT_FILE);
        match &account {
            Some(a) => write_private(&path, &serde_json::to_string_pretty(a).map_err(|e| e.to_string())?)?,
            None => match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
                _ => {}
            },
        }
        *self.account.locked() = account;
        self.progress.locked().clear();
        Ok(())
    }

    /// Desktop: the sign-in emulators get, when the player signed in with their password.
    #[cfg(not(target_os = "android"))]
    pub fn emulator_login(&self) -> Option<Login> {
        let a = self.account()?;
        Some(Login { user: a.user, token: a.token?, login_time: a.login_time })
    }

    fn remember(&self, id: &str, m: Match) {
        let mut all = self.matches.locked();
        all.insert(id.to_string(), m);
        if let Ok(text) = serde_json::to_string(&*all) {
            let _ = std::fs::create_dir_all(&self.cache_dir);
            let _ = std::fs::write(self.cache_dir.join("matches.json"), text);
        }
    }

    /// A console's games with hashes, from the cache while it is fresh (or when offline).
    async fn games(&self, console: u32, key: &str) -> Result<Vec<api::ListedGame>, String> {
        let file = self.cache_dir.join(format!("console-{console}.json"));
        let cached: Option<CachedList> = read_json(&file);
        if let Some(c) = &cached {
            if crate::romm::now() - c.fetched < LIST_MAX_AGE {
                return Ok(c.games.clone());
            }
        }
        match api::game_list(console, key).await {
            Ok(games) => {
                let list = CachedList { fetched: crate::romm::now(), games };
                if let Ok(text) = serde_json::to_string(&list) {
                    let _ = std::fs::create_dir_all(&self.cache_dir);
                    let _ = std::fs::write(&file, text);
                }
                Ok(list.games)
            }
            Err(e) => cached.map(|c| c.games).ok_or(e),
        }
    }

    /// The game's RetroAchievements id and how it was found, or None.
    async fn find(&self, game: &GameFile, console: u32, hashing: consoles::Hashing, key: &str) -> Result<Option<(u64, String)>, String> {
        if let Some(id) = game.ra_id {
            return Ok(Some((id, "romm".into())));
        }
        let stamp = file_stamp(&game.path);
        if let Some(m) = self.matches.locked().get(&game.id) {
            let fresh = m.game.is_some() || crate::romm::now() - m.at < LIST_MAX_AGE;
            if m.stamp == stamp && fresh {
                return Ok(m.game.map(|g| (g, m.by.clone())));
            }
        }
        let list = self.games(console, key).await?;
        let hash = if game.downloaded {
            let path = game.path.clone();
            tauri::async_runtime::spawn_blocking(move || hash::rom(&path, hashing)).await.ok().flatten()
        } else {
            None
        };
        let found = hash
            .and_then(|h| matching::by_hash(&list, &h))
            .map(|g| (g, "hash".to_string()))
            .or_else(|| matching::by_title(&list, &game.title).map(|g| (g, "title".to_string())));
        self.remember(&game.id, Match {
            stamp,
            game: found.as_ref().map(|f| f.0),
            by: found.as_ref().map_or_else(String::new, |f| f.1.clone()),
            at: crate::romm::now(),
        });
        Ok(found)
    }

    async fn progress(&self, game: u64, account: &Account, refresh: bool) -> Result<Progress, String> {
        if !refresh {
            if let Some((at, p)) = self.progress.locked().get(&game) {
                if at.elapsed() < PROGRESS_MAX_AGE {
                    return Ok(p.clone());
                }
            }
        }
        let p = api::progress(game, &account.user, &account.api_key).await?;
        self.progress.locked().insert(game, (Instant::now(), p.clone()));
        Ok(p)
    }

    /// The game's achievements and the player's progress.
    async fn for_game(&self, game: &GameFile, refresh: bool) -> Result<GameAchievements, String> {
        let Some(account) = self.account() else { return Ok(GameAchievements::SignedOut) };
        let Some((console, hashing)) = consoles::lookup(&game.platform) else { return Ok(GameAchievements::Unsupported) };
        match self.find(game, console, hashing, &account.api_key).await? {
            Some((id, by)) => Ok(GameAchievements::Found { matched_by: by, progress: self.progress(id, &account, refresh).await? }),
            None => Ok(GameAchievements::NotFound),
        }
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Writes a file only this user can read (on Unix), through a temporary file.
fn write_private(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut f = options.open(&tmp).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut f, text.as_bytes()).map_err(|e| e.to_string())?;
    drop(f);
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn file_stamp(path: &Path) -> String {
    match std::fs::metadata(path) {
        Ok(m) => {
            let modified = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            format!("{}-{modified}", m.len())
        }
        Err(_) => "none".into(),
    }
}

/// Unix seconds of `2016-03-12T17:47:29Z`.
fn unix(iso: &str) -> Option<i64> {
    let (date, time) = iso.trim_end_matches('Z').split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>());
    let (y, m, day) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let mut t = time.split(':').map(|p| p.parse::<i64>());
    let (h, min, s) = (t.next()?.ok()?, t.next()?.ok()?, t.next().unwrap_or(Ok(0)).ok()?);
    // Days from 1970-01-01 (Howard Hinnant's days_from_civil).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + h * 3600 + min * 60 + s)
}

/// Achievements unlocked at or after `since` (Unix seconds), newest first.
fn unlocked_since(p: &Progress, since: i64) -> Vec<&api::Achievement> {
    p.achievements.iter().filter(|a| a.unlocked.as_deref().and_then(unix).is_some_and(|t| t >= since)).collect()
}

/// A line for the player after a game closes, naming what they unlocked while playing.
pub async fn session_note(app: &AppHandle, game_id: &str, started: i64) -> Option<String> {
    let ra = app.state::<Achievements>();
    let account = ra.account()?;
    let game = app.state::<Library>().game_file(game_id).await.ok()?;
    let (console, hashing) = consoles::lookup(&game.platform)?;
    let (id, _) = ra.find(&game, console, hashing, &account.api_key).await.ok()??;
    let p = ra.progress(id, &account, true).await.ok()?;
    // A minute of slack for clocks that disagree.
    let new = unlocked_since(&p, started - 60);
    match new.as_slice() {
        [] => None,
        [one] => Some(format!("Achievement unlocked: {} ({}/{})", one.title, p.earned, p.total)),
        many => {
            let names: Vec<&str> = many.iter().take(3).map(|a| a.title.as_str()).collect();
            let more = if many.len() > 3 { format!(" and {} more", many.len() - 3) } else { String::new() };
            Some(format!("{} achievements unlocked: {}{more} ({}/{})", many.len(), names.join(", "), p.earned, p.total))
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum GameAchievements {
    SignedOut,
    /// RetroAchievements has no sets for this console.
    Unsupported,
    /// No set matches this game's ROM or title.
    NotFound,
    Found { matched_by: String, progress: Progress },
}

#[derive(Serialize)]
pub struct AccountInfo {
    user: Option<String>,
    /// Whether emulators get signed in too (a password was given once).
    emulators: bool,
}

fn info(a: Option<&Account>) -> AccountInfo {
    AccountInfo { user: a.map(|a| a.user.clone()), emulators: a.is_some_and(|a| a.token.is_some()) }
}

#[tauri::command]
pub fn ra_account(ra: State<'_, Achievements>) -> AccountInfo {
    info(ra.account().as_ref())
}

/// Signs in with the user name and web API key (checked against the player's profile). A
/// password, when given, is used once to get the login token for emulators and not kept.
#[tauri::command]
pub async fn ra_sign_in(
    ra: State<'_, Achievements>,
    user: String,
    api_key: String,
    password: Option<String>,
) -> Result<AccountInfo, String> {
    let (user, api_key) = (user.trim().to_string(), api_key.trim().to_string());
    if user.is_empty() || api_key.is_empty() {
        return Err("Enter your user name and web API key".into());
    }
    let profile = api::profile(&user, &api_key).await?;
    let mut account = Account { user: profile.user, api_key, token: None, login_time: 0 };
    if let Some(password) = password.filter(|p| !p.is_empty()) {
        let (name, token) = api::login(&user, &password).await?;
        if !name.eq_ignore_ascii_case(&account.user) {
            return Err("The password belongs to a different account".into());
        }
        account.token = Some(token);
        account.login_time = crate::romm::now();
    } else if let Some(old) = ra.account().filter(|a| a.user.eq_ignore_ascii_case(&account.user)) {
        // Changing only the key keeps emulators signed in.
        account.token = old.token;
        account.login_time = old.login_time;
    }
    ra.save_account(Some(account.clone()))?;
    Ok(info(Some(&account)))
}

/// Forgets the sign-in. Emulators that were signed in keep their own copy until the player
/// signs out there.
#[tauri::command]
pub fn ra_sign_out(ra: State<'_, Achievements>) -> Result<(), String> {
    ra.save_account(None)
}

#[tauri::command]
pub async fn ra_game_progress(
    ra: State<'_, Achievements>,
    lib: State<'_, Library>,
    id: String,
    refresh: bool,
) -> Result<GameAchievements, String> {
    if ra.account().is_none() {
        return Ok(GameAchievements::SignedOut);
    }
    let game = lib.game_file(&id).await?;
    ra.for_game(&game, refresh).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_dates() {
        assert_eq!(unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix("2016-03-12T17:47:29Z"), Some(1457804849));
        assert_eq!(unix("2024-02-29T12:00:00Z"), Some(1709208000));
        assert_eq!(unix("nonsense"), None);
    }

    #[test]
    fn finds_this_sessions_unlocks() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"ID":1,"Title":"G","Achievements":{
              "1":{"ID":1,"Title":"Old","Points":1,"DateEarned":"2016-03-12 17:47:29"},
              "2":{"ID":2,"Title":"New","Points":1,"DateEarned":"2024-02-29 12:00:00"},
              "3":{"ID":3,"Title":"Locked","Points":1}}}"#,
        )
        .unwrap();
        let p = api::parse_progress(&v).unwrap();
        let new: Vec<&str> = unlocked_since(&p, 1709200000).iter().map(|a| a.title.as_str()).collect();
        assert_eq!(new, ["New"]);
    }

    #[test]
    fn account_file_is_private() {
        let dir = std::env::temp_dir().join(format!("romora-ra-account-{}", std::process::id()));
        let path = dir.join(ACCOUNT_FILE);
        write_private(&path, "{}").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
        std::fs::remove_dir_all(dir).ok();
    }
}
