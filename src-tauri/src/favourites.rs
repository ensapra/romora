//! Favourites and the optional GitHub sign-in. A ★ works without an account; signed in, the
//! choices sync through the settings gist (`gist.rs`) and starring a project's repository on
//! GitHub counts too (read only). Ratings come from the Addons' sources, not from Romora.

use crate::locks::MutexExt;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::catalog::Manifest;
use crate::options::{self, Mine};
use crate::secrets::SecretStore;

pub const OWNER: &str = "ensapra";
pub const REPO: &str = "romora";
/// How long the list of starred repositories is used before asking GitHub again.
const FRESH_FOR: Duration = Duration::from_secs(30 * 60);

/// Client id of the "Romora Launcher" GitHub App, which has device flow enabled. It is
/// public by design (device flow has no secret). Builds can override it with
/// `ROMORA_GITHUB_CLIENT_ID` (forks with their own app); unset or empty uses this one.
const CLIENT_ID: &str = match option_env!("ROMORA_GITHUB_CLIENT_ID") {
    Some(id) if !id.is_empty() => id,
    _ => "Iv23liavZP7Z3Ot2Ug4n",
};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GithubAuth {
    login: String,
    /// Kept in the secret store, never in `github.json`; read only to migrate old files.
    #[serde(default, skip_serializing)]
    token: String,
}

const GITHUB_SECRET: &str = "github";

/// The saved GitHub sign-in: the name from `github.json` and the token from the secret
/// store. A `github.json` from an older version that still holds the token is migrated.
fn load_auth(config_dir: &Path, secrets: &dyn SecretStore) -> Option<GithubAuth> {
    let path = config_dir.join("github.json");
    let mut auth: GithubAuth = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
    if !auth.token.is_empty() {
        if secrets.set(GITHUB_SECRET, &auth.token).is_ok() {
            let _ = std::fs::write(&path, serde_json::to_string(&auth).ok()?);
        }
        return Some(auth);
    }
    auth.token = secrets.get(GITHUB_SECRET).ok()??;
    Some(auth)
}

pub struct Favourites {
    config_dir: PathBuf,
    secrets: Arc<dyn SecretStore>,
    auth: Mutex<Option<GithubAuth>>,
    /// The player's own ★ choices, kept on this device.
    picks: Mutex<Picks>,
    /// Project ids whose GitHub repo the signed-in player has starred, and when checked.
    starred: Mutex<Option<(Instant, HashSet<String>)>>,
}

impl Favourites {
    pub fn new(app: &tauri::AppHandle, secrets: Arc<dyn SecretStore>) -> Self {
        use tauri::Manager;
        let config_dir = app.path().app_config_dir().expect("config dir");
        let auth = load_auth(&config_dir, &*secrets);
        let picks = Picks::load(&config_dir);
        Self { config_dir, secrets, auth: Mutex::new(auth), picks: Mutex::new(picks), starred: Mutex::new(None) }
    }

    /// The signed-in GitHub login and token.
    pub fn account(&self) -> Result<(String, String), String> {
        self.auth
            .locked()
            .as_ref()
            .map(|a| (a.login.clone(), a.token.clone()))
            .ok_or_else(|| "Sign in with GitHub first".to_string())
    }

    fn token(&self) -> Result<String, String> {
        self.auth
            .locked()
            .as_ref()
            .map(|a| a.token.clone())
            .ok_or_else(|| "Sign in with GitHub first".to_string())
    }

    fn save_auth(&self, auth: Option<GithubAuth>) -> Result<(), String> {
        let path = self.config_dir.join("github.json");
        match &auth {
            Some(a) => {
                self.secrets.set(GITHUB_SECRET, &a.token)?;
                std::fs::create_dir_all(&self.config_dir).map_err(|e| e.to_string())?;
                let text = serde_json::to_string(a).map_err(|e| e.to_string())?;
                std::fs::write(&path, text).map_err(|e| e.to_string())?;
            }
            None => {
                std::fs::remove_file(&path).ok();
                self.secrets.delete(GITHUB_SECRET)?;
            }
        }
        *self.auth.locked() = auth;
        *self.starred.locked() = None;
        Ok(())
    }

    fn save_picks(&self, picks: &Picks) -> Result<(), String> {
        std::fs::create_dir_all(&self.config_dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(picks).map_err(|e| e.to_string())?;
        let tmp = self.config_dir.join("picks.json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, self.config_dir.join("picks.json")).map_err(|e| e.to_string())
    }

    /// Catalog entries whose repo the player starred on GitHub. Empty when signed out or
    /// when GitHub refuses (for example, the app was not granted Starring).
    async fn starred(&self, catalog: &[Manifest]) -> HashSet<String> {
        if let Some((at, set)) = &*self.starred.locked() {
            if at.elapsed() < FRESH_FOR {
                return set.clone();
            }
        }
        let Ok(token) = self.token() else { return HashSet::new() };
        // Stars live on GitHub: one paged list of the player's stars, matched by repository.
        let mut repos = HashSet::new();
        for page in 1..=10 {
            let url = format!("https://api.github.com/user/starred?per_page=100&page={page}");
            let Ok(r) = crate::romm::http().get(url).bearer_auth(&token).header("Accept", "application/vnd.github+json").send().await else { break };
            let Ok(list) = r.json::<Vec<Value>>().await else { break };
            let n = list.len();
            repos.extend(list.iter().filter_map(|v| v["full_name"].as_str()).map(|r| crate::catalog::key_of("github.com", r)));
            if n < 100 {
                break;
            }
        }
        let set: HashSet<String> = catalog.iter().filter(|m| repos.contains(&m.source.key())).map(|m| m.id.clone()).collect();
        *self.starred.locked() = Some((Instant::now(), set.clone()));
        set
    }

    /// Favourites on this device plus starred repos.
    async fn favourites(&self, catalog: &[Manifest]) -> HashSet<String> {
        let starred = self.starred(catalog).await;
        effective_favourites(&starred, &self.picks.locked().favourites)
    }
}

/// Milliseconds since 1970, used to tell which side changed a pick last.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// One ★ choice: `on: false` means "not a favourite, even though I starred its repo".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub on: bool,
    /// When it was made, in milliseconds since 1970; the newest wins when syncing.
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

/// Merges ★ choices from two devices: for each entry, the newer choice wins.
pub fn merge_choices(a: &BTreeMap<String, Choice>, b: &BTreeMap<String, Choice>) -> BTreeMap<String, Choice> {
    let mut out = a.clone();
    for (id, c) in b {
        match out.get(id) {
            Some(mine) if mine.at >= c.at => {}
            _ => {
                out.insert(id.clone(), *c);
            }
        }
    }
    out
}

/// Starred repos plus ★ choices, minus the ones un-★ed in the app.
fn effective_favourites(starred: &HashSet<String>, choices: &BTreeMap<String, Choice>) -> HashSet<String> {
    let mut set = starred.clone();
    for (id, c) in choices {
        if c.on {
            set.insert(id.clone());
        } else {
            set.remove(id);
        }
    }
    set
}

// ---------------------------------------------------------------------------
// Commands

#[derive(Serialize)]
pub struct Account {
    /// False until the GitHub App's client id is built in.
    sign_in_available: bool,
    login: Option<String>,
}

#[tauri::command]
pub fn github_account(favourites: State<'_, Favourites>) -> Account {
    Account {
        sign_in_available: !CLIENT_ID.is_empty(),
        login: favourites.auth.locked().as_ref().map(|a| a.login.clone()),
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceCode {
    device_code: String,
    user_code: String,
    verification_uri: String,
    interval: u64,
    expires_in: u64,
}

/// Starts GitHub's device flow: the player opens the link and types the code.
#[tauri::command]
pub async fn github_sign_in_start() -> Result<DeviceCode, String> {
    if CLIENT_ID.is_empty() {
        return Err("Voting is not set up in this build yet".into());
    }
    let r = crate::romm::http()
        .post("https://github.com/login/device/code")
        .header("Accept", "application/json")
        .form(&[("client_id", CLIENT_ID)])
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    let status = r.status();
    let text = r.text().await.map_err(|e| format!("Could not read GitHub's reply: {e}"))?;
    parse_device_code(status.as_u16(), &text)
}

/// GitHub's reply to a device code request, or a message saying why it refused.
fn parse_device_code(status: u16, text: &str) -> Result<DeviceCode, String> {
    let value: Value = serde_json::from_str(text).map_err(|_| {
        let snippet: String = text.chars().take(120).collect();
        format!("GitHub sent an unexpected reply ({status}): {snippet}")
    })?;
    if let Some(error) = value["error"].as_str() {
        return Err(match error {
            "device_flow_disabled" => "Device sign-in is off for the Romora GitHub App. Tick \"Enable Device Flow\" in the app's settings on GitHub.".into(),
            "incorrect_client_credentials" | "not_found" => "GitHub does not know this app's client id".into(),
            other => {
                let detail = value["error_description"].as_str().unwrap_or(other);
                format!("GitHub refused sign-in: {detail}")
            }
        });
    }
    serde_json::from_value(value).map_err(|e| format!("GitHub sent an unexpected reply ({status}): {e}"))
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SignIn {
    /// Not confirmed yet; ask again after `interval` seconds.
    Pending { interval: Option<u64> },
    Done { login: String },
}

/// Checks once whether the player has entered the code. The UI calls it every interval.
#[tauri::command]
pub async fn github_sign_in_poll(favourites: State<'_, Favourites>, device_code: String) -> Result<SignIn, String> {
    let r: Value = crate::romm::http()
        .post("https://github.com/login/oauth/access_token")
        .header("Accept", "application/json")
        .form(&[
            ("client_id", CLIENT_ID),
            ("device_code", device_code.as_str()),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ])
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    match r["error"].as_str() {
        Some("authorization_pending") => return Ok(SignIn::Pending { interval: None }),
        Some("slow_down") => return Ok(SignIn::Pending { interval: r["interval"].as_u64() }),
        Some("expired_token") => return Err("The code expired. Start again.".into()),
        Some("access_denied") => return Err("Sign-in was cancelled on GitHub".into()),
        Some("device_flow_disabled") => {
            return Err("Device sign-in is off for the Romora GitHub App. Tick \"Enable Device Flow\" in its settings.".into());
        }
        Some(other) => return Err(format!("GitHub sign-in failed: {other}")),
        None => {}
    }
    let token = r["access_token"].as_str().ok_or("GitHub did not send a token")?.to_string();
    let user: Value = crate::romm::http()
        .get("https://api.github.com/user")
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let login = user["login"].as_str().ok_or("Could not read your GitHub name")?.to_string();
    favourites.save_auth(Some(GithubAuth { login: login.clone(), token }))?;
    Ok(SignIn::Done { login })
}

#[tauri::command]
pub fn github_sign_out(favourites: State<'_, Favourites>) -> Result<(), String> {
    favourites.save_auth(None)
}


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
    Ok(ranked(&favourites, options::Game { platform, title, sha1, igdb }).await)
}

/// Every way to play `game` on this device, best first. Used by the info panel, the
/// download picker and the launcher, so all three agree on what "recommended" means.
pub async fn ranked(favourites: &Favourites, game: options::Game) -> Vec<options::PlayOption> {
    let catalog = crate::catalog::all();
    let settings = crate::settings::Settings::default();
    let platform = crate::catalog::current_platform();
    let mine = Mine { favourites: favourites.favourites(&catalog).await };
    options::for_game(&game, &catalog, &mine, &settings, platform)
}

/// Marks a recomp or emulator as a favourite, or not. Works without a GitHub account;
/// signed in, the choices sync through the settings gist. GitHub stars are only read.
#[tauri::command]
pub fn set_favourite(favourites: State<'_, Favourites>, id: String, favourite: bool) -> Result<(), String> {
    if !crate::catalog::all().iter().any(|m| m.id == id) {
        return Err(format!("{id} is not in the catalog"));
    }
    let mut picks = favourites.picks.locked();
    picks.favourites.insert(id, Choice { on: favourite, at: now_ms() });
    favourites.save_picks(&picks)
}

/// The player's ★ choices, for settings sync.
#[tauri::command]
pub fn favourite_choices(favourites: State<'_, Favourites>) -> BTreeMap<String, Choice> {
    favourites.picks.locked().favourites.clone()
}

/// Merges ★ choices synced from other devices into this one (newest choice per entry wins)
/// and returns the result.
#[tauri::command]
pub fn merge_favourite_choices(
    favourites: State<'_, Favourites>,
    choices: BTreeMap<String, Choice>,
) -> Result<BTreeMap<String, Choice>, String> {
    let mut picks = favourites.picks.locked();
    picks.favourites = merge_choices(&picks.favourites, &choices);
    favourites.save_picks(&picks)?;
    Ok(picks.favourites.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_token_moves_out_of_github_json() {
        let dir = std::env::temp_dir().join(format!("romora-ghauth-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("github.json"), r#"{"login":"pau","token":"gho_secret"}"#).unwrap();
        let store = crate::secrets::MemoryStore::default();
        let auth = load_auth(&dir, &store).unwrap();
        assert_eq!(auth.token, "gho_secret");
        let file = std::fs::read_to_string(dir.join("github.json")).unwrap();
        assert!(!file.contains("gho_secret"), "{file}");
        assert_eq!(load_auth(&dir, &store).unwrap().token, "gho_secret");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn choices_override_stars() {
        let starred = HashSet::from(["ares".to_string(), "mgba".to_string()]);
        let choices = BTreeMap::from([
            ("mgba".to_string(), Choice { on: false, at: 1 }),
            ("duckstation".to_string(), Choice { on: true, at: 1 }),
        ]);
        let mut got: Vec<String> = effective_favourites(&starred, &choices).into_iter().collect();
        got.sort();
        assert_eq!(got, ["ares", "duckstation"]);
    }

    #[test]
    fn merging_keeps_the_newest_choice_per_entry() {
        let device = BTreeMap::from([
            ("ares".to_string(), Choice { on: true, at: 10 }),
            ("mgba".to_string(), Choice { on: true, at: 5 }),
        ]);
        let gist = BTreeMap::from([
            ("mgba".to_string(), Choice { on: false, at: 9 }),
            ("melonds".to_string(), Choice { on: true, at: 1 }),
        ]);
        let merged = merge_choices(&device, &gist);
        assert_eq!(merged.len(), 3, "nothing from either side is lost");
        assert!(merged["ares"].on);
        assert!(!merged["mgba"].on, "the newer un-favourite wins");
        assert!(merged["melonds"].on);
        assert_eq!(merge_choices(&gist, &device), merged);
    }

    #[test]
    fn device_code_errors_are_explained() {
        let ok = parse_device_code(
            200,
            r#"{"device_code":"d","user_code":"AB-CD","verification_uri":"https://github.com/login/device","expires_in":899,"interval":5}"#,
        )
        .unwrap();
        assert_eq!(ok.user_code, "AB-CD");
        let off = parse_device_code(400, r#"{"error":"device_flow_disabled","error_description":"x"}"#).unwrap_err();
        assert!(off.contains("Enable Device Flow"));
        let other = parse_device_code(400, r#"{"error":"weird","error_description":"Something broke"}"#).unwrap_err();
        assert!(other.contains("Something broke"));
        assert!(parse_device_code(404, "<html>Not Found</html>").unwrap_err().contains("404"));
    }
}
