//! Community scores: thumbs up and down on GitHub Discussions, one Discussion per
//! catalog entry per game.
//!
//! Reading needs no account: a scheduled Action tallies the reactions into `scores.json`
//! on the `scores` branch, and the app downloads that file. Voting signs the player in
//! with GitHub's device flow and adds a reaction to the Discussion, creating it on the
//! first vote. See `docs/scores.md`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State};

use crate::catalog::Manifest;
use crate::secrets::SecretStore;
use crate::options::{self, Mine, Score, Vote};

pub const OWNER: &str = "ensapra";
pub const REPO: &str = "romora";
/// Discussion category that holds one Discussion per catalog entry per game.
pub const CATEGORY: &str = "scores";
const SCORES_URL: &str = "https://raw.githubusercontent.com/ensapra/romora/scores/scores.json";
/// How long a downloaded `scores.json` is used before fetching it again.
const FRESH_FOR: Duration = Duration::from_secs(30 * 60);
/// Marks a Discussion as a Romora score, followed by its key as JSON.
pub const MARKER: &str = "romora-score";

/// Client id of the Romora GitHub App, which has device flow enabled. It is public by
/// design (device flow has no secret). Builds can override it with
/// `ROMORA_GITHUB_CLIENT_ID`; empty means voting is not set up yet.
const CLIENT_ID: &str = match option_env!("ROMORA_GITHUB_CLIENT_ID") {
    Some(id) => id,
    None => "",
};

// ---------------------------------------------------------------------------
// scores.json

/// Votes on one Discussion, or summed over several.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Tally {
    pub up: u32,
    pub down: u32,
    /// GraphQL node id of the Discussion, so the app can react without searching.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discussion: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl Tally {
    pub fn score(&self) -> Score {
        let votes = self.up + self.down;
        let average = if votes == 0 { 0.0 } else { 5.0 * self.up as f32 / votes as f32 };
        Score { average, votes }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScoresFile {
    #[serde(default)]
    pub updated: Option<String>,
    /// Catalog id to its votes summed over every game.
    #[serde(default)]
    pub entries: HashMap<String, Tally>,
    /// Game key (see [`game_key`]) to catalog id to votes for that pair.
    #[serde(default)]
    pub games: HashMap<String, HashMap<String, Tally>>,
}

impl ScoresFile {
    /// Scores to rank the options of one game: votes for this game when it has any,
    /// otherwise the entry's votes over all games.
    pub fn for_game(&self, key: &str) -> HashMap<String, Score> {
        let mut out: HashMap<String, Score> =
            self.entries.iter().map(|(id, t)| (id.clone(), t.score())).collect();
        if let Some(per_game) = self.games.get(key) {
            for (id, t) in per_game {
                if t.up + t.down > 0 {
                    out.insert(id.clone(), t.score());
                }
            }
        }
        out
    }

    fn discussion(&self, key: &str, entry: &str) -> Option<String> {
        self.games.get(key)?.get(entry)?.discussion.clone()
    }
}

/// A stable name for a game that survives the usual title differences between sources:
/// `n64/legend-of-zelda-majoras-mask` for both "The Legend of Zelda: Majora's Mask" and
/// "Legend of Zelda, The - Majora's Mask (USA)".
pub fn game_key(platform: &str, title: &str) -> String {
    let mut clean = String::new();
    let mut depth = 0;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            '\'' | '’' => {}
            _ if depth == 0 => clean.push(c),
            _ => {}
        }
    }
    let words: Vec<String> = clean
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .filter(|w| w != "the")
        .collect();
    format!("{}/{}", platform.to_lowercase(), words.join("-"))
}

// ---------------------------------------------------------------------------
// State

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

pub struct Scores {
    config_dir: PathBuf,
    secrets: Arc<dyn SecretStore>,
    cache_dir: PathBuf,
    file: Mutex<Option<(Instant, ScoresFile)>>,
    auth: Mutex<Option<GithubAuth>>,
    /// Discussions this device created since `scores.json` was last downloaded.
    created: Mutex<HashMap<(String, String), String>>,
    /// Favourites kept on this device, by catalog id.
    favourites: Mutex<HashSet<String>>,
    /// Catalog ids whose GitHub repo the signed-in player has starred, and when checked.
    starred: Mutex<Option<(Instant, HashSet<String>)>>,
}

impl Scores {
    pub fn new(app: &AppHandle, secrets: Arc<dyn SecretStore>) -> Self {
        let paths = app.path();
        let config_dir = paths.app_config_dir().expect("config dir");
        let cache_dir = paths.app_cache_dir().expect("cache dir");
        let auth = load_auth(&config_dir, &*secrets);
        let favourites = read_favourites(&config_dir);
        Self {
            config_dir,
            secrets,
            cache_dir,
            file: Mutex::new(None),
            auth: Mutex::new(auth),
            created: Mutex::new(HashMap::new()),
            favourites: Mutex::new(favourites),
            starred: Mutex::new(None),
        }
    }

    fn cache_path(&self) -> PathBuf {
        self.cache_dir.join("scores.json")
    }

    /// The latest scores: from memory while fresh, else downloaded, else the last copy
    /// on disk, else empty. Never fails, so ranking always works offline.
    pub async fn current(&self) -> ScoresFile {
        if let Some((at, file)) = &*self.file.lock().unwrap() {
            if at.elapsed() < FRESH_FOR {
                return file.clone();
            }
        }
        let file = match download().await {
            Ok((file, text)) => {
                std::fs::create_dir_all(&self.cache_dir).ok();
                std::fs::write(self.cache_path(), text).ok();
                self.created.lock().unwrap().clear();
                file
            }
            Err(_) => read_cached(&self.cache_path()).unwrap_or_default(),
        };
        *self.file.lock().unwrap() = Some((Instant::now(), file.clone()));
        file
    }

    fn token(&self) -> Result<String, String> {
        self.auth
            .lock()
            .unwrap()
            .as_ref()
            .map(|a| a.token.clone())
            .ok_or_else(|| "Sign in with GitHub to vote".to_string())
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
        *self.auth.lock().unwrap() = auth;
        *self.starred.lock().unwrap() = None;
        Ok(())
    }

    fn save_favourites(&self, set: &HashSet<String>) -> Result<(), String> {
        let mut list: Vec<&String> = set.iter().collect();
        list.sort();
        std::fs::create_dir_all(&self.config_dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
        std::fs::write(self.config_dir.join("favourites.json"), text).map_err(|e| e.to_string())
    }

    /// Catalog entries whose repo the player starred on GitHub. Empty when signed out or
    /// when GitHub refuses (for example, the app was not granted Starring).
    async fn starred(&self, catalog: &[Manifest]) -> HashSet<String> {
        if let Some((at, set)) = &*self.starred.lock().unwrap() {
            if at.elapsed() < FRESH_FOR {
                return set.clone();
            }
        }
        let Ok(token) = self.token() else { return HashSet::new() };
        let checks = catalog.iter().map(|m| {
            let token = token.clone();
            async move {
                let url = format!("https://api.github.com/user/starred/{}", m.source.github);
                let r = crate::romm::http().get(url).bearer_auth(token).send().await.ok()?;
                (r.status() == reqwest::StatusCode::NO_CONTENT).then(|| m.id.clone())
            }
        });
        let set: HashSet<String> = futures_util::future::join_all(checks).await.into_iter().flatten().collect();
        *self.starred.lock().unwrap() = Some((Instant::now(), set.clone()));
        set
    }

    /// Favourites on this device plus starred repos.
    async fn favourites(&self, catalog: &[Manifest]) -> HashSet<String> {
        let mut set = self.starred(catalog).await;
        set.extend(self.favourites.lock().unwrap().iter().cloned());
        set
    }

    /// The signed-in player's votes on a game's options, by catalog id. Options without
    /// a Discussion yet, or any failure, mean no vote.
    async fn votes(&self, key: &str, ids: &[String]) -> HashMap<String, Vote> {
        let Ok(token) = self.token() else { return HashMap::new() };
        let file = self.current().await;
        let created = self.created.lock().unwrap().clone();
        let known: Vec<(String, String)> = ids
            .iter()
            .filter_map(|id| {
                let d = file
                    .discussion(key, id)
                    .or_else(|| created.get(&(key.to_string(), id.clone())).cloned())?;
                Some((id.clone(), d))
            })
            .collect();
        if known.is_empty() {
            return HashMap::new();
        }
        let nodes: Vec<&str> = known.iter().map(|(_, d)| d.as_str()).collect();
        let Ok(data) = graphql(
            &token,
            "query($ids: [ID!]!) { nodes(ids: $ids) { ... on Discussion { id
               reactionGroups { content viewerHasReacted } } } }",
            json!({ "ids": nodes }),
        )
        .await
        else {
            return HashMap::new();
        };
        let mut out = HashMap::new();
        for node in data["nodes"].as_array().into_iter().flatten() {
            let Some((id, _)) = known.iter().find(|(_, d)| node["id"] == d.as_str()) else { continue };
            let reacted = |c: &str| {
                node["reactionGroups"]
                    .as_array()
                    .is_some_and(|g| g.iter().any(|g| g["content"] == c && g["viewerHasReacted"] == true))
            };
            let vote = match (reacted("THUMBS_UP"), reacted("THUMBS_DOWN")) {
                (true, false) => Vote::Up,
                (false, true) => Vote::Down,
                _ => Vote::None,
            };
            out.insert(id.clone(), vote);
        }
        out
    }

    /// The Discussion for a game and catalog entry, created when nobody has voted yet.
    async fn discussion(&self, token: &str, key: &str, entry: &str, title: &str) -> Result<String, String> {
        if let Some(id) = self.current().await.discussion(key, entry) {
            return Ok(id);
        }
        let pair = (key.to_string(), entry.to_string());
        if let Some(id) = self.created.lock().unwrap().get(&pair) {
            return Ok(id.clone());
        }
        let name = discussion_title(entry, key);
        let found = graphql(
            token,
            "query($q: String!) { search(query: $q, type: DISCUSSION, first: 10) {
               nodes { ... on Discussion { id title category { slug } } } } }",
            json!({ "q": format!("repo:{OWNER}/{REPO} in:title \"{name}\"") }),
        )
        .await?;
        let existing = found["search"]["nodes"].as_array().and_then(|nodes| {
            nodes.iter().find(|n| n["title"] == name.as_str() && n["category"]["slug"] == CATEGORY)
        });
        let id = match existing {
            Some(n) => n["id"].as_str().unwrap_or_default().to_string(),
            None => {
                let repo = graphql(
                    token,
                    "query($o: String!, $n: String!) { repository(owner: $o, name: $n) {
                       id discussionCategories(first: 50) { nodes { id slug } } } }",
                    json!({ "o": OWNER, "n": REPO }),
                )
                .await?;
                let category = repo["repository"]["discussionCategories"]["nodes"]
                    .as_array()
                    .and_then(|c| c.iter().find(|c| c["slug"] == CATEGORY))
                    .and_then(|c| c["id"].as_str())
                    .ok_or("Voting is not open yet: the Scores category is missing on GitHub")?;
                let made = graphql(
                    token,
                    "mutation($r: ID!, $c: ID!, $t: String!, $b: String!) {
                       createDiscussion(input: { repositoryId: $r, categoryId: $c, title: $t, body: $b }) {
                         discussion { id } } }",
                    json!({
                        "r": repo["repository"]["id"],
                        "c": category,
                        "t": name,
                        "b": discussion_body(entry, key, title),
                    }),
                )
                .await?;
                made["createDiscussion"]["discussion"]["id"].as_str().unwrap_or_default().to_string()
            }
        };
        if id.is_empty() {
            return Err("GitHub did not return the Discussion".into());
        }
        self.created.lock().unwrap().insert(pair, id.clone());
        Ok(id)
    }
}

fn read_favourites(dir: &Path) -> HashSet<String> {
    std::fs::read_to_string(dir.join("favourites.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn read_cached(path: &Path) -> Option<ScoresFile> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

async fn download() -> Result<(ScoresFile, String), String> {
    let r = crate::romm::http()
        .get(SCORES_URL)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("scores.json: {}", r.status()));
    }
    let text = r.text().await.map_err(|e| e.to_string())?;
    let file = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok((file, text))
}

pub fn discussion_title(entry: &str, key: &str) -> String {
    format!("{entry} · {key}")
}

fn discussion_body(entry: &str, key: &str, title: &str) -> String {
    let marker = json!({ "entry": entry, "game": key });
    format!(
        "How well does **{entry}** play **{title}**?\n\n\
         React with 👍 if it plays well and 👎 if it does not. Romora counts these two \
         reactions to recommend the best way to play each game. Comments with tips or \
         problems are welcome.\n\n<!-- {MARKER} {marker} -->"
    )
}

async fn graphql(token: &str, query: &str, variables: Value) -> Result<Value, String> {
    let r = crate::romm::http()
        .post("https://api.github.com/graphql")
        .bearer_auth(token)
        .json(&json!({ "query": query, "variables": variables }))
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    if r.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err("Your GitHub sign-in has expired. Sign in again to vote.".into());
    }
    let body: Value = r.json().await.map_err(|e| e.to_string())?;
    if let Some(errors) = body["errors"].as_array().filter(|e| !e.is_empty()) {
        let msg = errors[0]["message"].as_str().unwrap_or("GitHub refused the request");
        return Err(msg.to_string());
    }
    Ok(body["data"].clone())
}

// ---------------------------------------------------------------------------
// Commands

#[derive(Serialize)]
pub struct Account {
    /// False until the GitHub App's client id is built in.
    voting_available: bool,
    login: Option<String>,
}

#[tauri::command]
pub fn github_account(scores: State<'_, Scores>) -> Account {
    Account {
        voting_available: !CLIENT_ID.is_empty(),
        login: scores.auth.lock().unwrap().as_ref().map(|a| a.login.clone()),
    }
}

#[derive(Serialize, Deserialize)]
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
    r.json().await.map_err(|e| format!("GitHub sent an unexpected reply: {e}"))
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
pub async fn github_sign_in_poll(scores: State<'_, Scores>, device_code: String) -> Result<SignIn, String> {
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
    scores.save_auth(Some(GithubAuth { login: login.clone(), token }))?;
    Ok(SignIn::Done { login })
}

#[tauri::command]
pub fn github_sign_out(scores: State<'_, Scores>) -> Result<(), String> {
    scores.save_auth(None)
}


/// Ranked ways to play a game on this device: the player's own picks first, then the
/// community scores.
#[tauri::command]
pub async fn play_options(
    scores: State<'_, Scores>,
    platform: String,
    title: String,
    sha1: Option<String>,
) -> Result<Vec<options::PlayOption>, String> {
    let key = game_key(&platform, &title);
    let catalog = crate::catalog::bundled();
    let community = scores.current().await.for_game(&key);
    let game = options::Game { platform, title, sha1 };
    // Settings are not stored yet; defaults until they are.
    let settings = crate::settings::Settings::default();
    let platform = crate::catalog::current_platform();
    let candidates = options::for_game(&game, &catalog, &community, &Mine::default(), &settings, platform);
    let ids: Vec<String> = candidates.into_iter().map(|o| o.id).collect();
    let (favourites, votes) = futures_util::join!(scores.favourites(&catalog), scores.votes(&key, &ids));
    let mine = Mine { favourites, votes };
    Ok(options::for_game(&game, &catalog, &community, &mine, &settings, platform))
}

/// Marks a recomp or emulator as a favourite, or not. Signed in, this also stars (or
/// unstars) its GitHub repo, so favourites follow the player to other devices.
#[tauri::command]
pub async fn set_favourite(scores: State<'_, Scores>, id: String, favourite: bool) -> Result<(), String> {
    let manifest = crate::catalog::bundled()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| format!("{id} is not in the catalog"))?;
    {
        let mut set = scores.favourites.lock().unwrap();
        if favourite {
            set.insert(id.clone());
        } else {
            set.remove(&id);
        }
        scores.save_favourites(&set)?;
    }
    let Ok(token) = scores.token() else { return Ok(()) };
    let url = format!("https://api.github.com/user/starred/{}", manifest.source.github);
    let req = if favourite { crate::romm::http().put(url) } else { crate::romm::http().delete(url) };
    let starred = req
        .bearer_auth(token)
        .header("Content-Length", "0")
        .send()
        .await
        .is_ok_and(|r| r.status().is_success());
    if starred {
        if let Some((_, set)) = &mut *scores.starred.lock().unwrap() {
            if favourite {
                set.insert(id);
            } else {
                set.remove(&id);
            }
        }
    }
    Ok(())
}

/// Votes for (or against) playing a game with a catalog entry. `none` takes a vote back.
/// Counts update the next time the scores Action runs.
#[tauri::command]
pub async fn vote(
    scores: State<'_, Scores>,
    platform: String,
    title: String,
    id: String,
    vote: Vote,
) -> Result<(), String> {
    // Only catalog entries can be voted on, so a bad call can't open Discussions for anything.
    if !crate::catalog::bundled().iter().any(|m| m.id == id) {
        return Err(format!("{id} is not in the catalog"));
    }
    let token = scores.token()?;
    let key = game_key(&platform, &title);
    if key.ends_with('/') {
        return Err("This game has no title to vote on".into());
    }
    let discussion = scores.discussion(&token, &key, &id, &title).await?;
    let (add, remove): (Option<&str>, &[&str]) = match vote {
        Vote::Up => (Some("THUMBS_UP"), &["THUMBS_DOWN"]),
        Vote::Down => (Some("THUMBS_DOWN"), &["THUMBS_UP"]),
        Vote::None => (None, &["THUMBS_UP", "THUMBS_DOWN"]),
    };
    for content in remove {
        graphql(
            &token,
            "mutation($s: ID!, $c: ReactionContent!) { removeReaction(input: { subjectId: $s, content: $c }) { clientMutationId } }",
            json!({ "s": discussion, "c": content }),
        )
        .await?;
    }
    if let Some(content) = add {
        graphql(
            &token,
            "mutation($s: ID!, $c: ReactionContent!) { addReaction(input: { subjectId: $s, content: $c }) { clientMutationId } }",
            json!({ "s": discussion, "c": content }),
        )
        .await?;
    }
    Ok(())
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
    fn game_keys_ignore_articles_punctuation_and_regions() {
        let a = game_key("n64", "The Legend of Zelda: Majora's Mask");
        assert_eq!(a, "n64/legend-of-zelda-majoras-mask");
        assert_eq!(game_key("N64", "Legend of Zelda, The - Majora's Mask (USA) [!]"), a);
        assert_eq!(game_key("psx", "Crash Bandicoot"), "psx/crash-bandicoot");
    }

    #[test]
    fn thumbs_become_a_five_point_score() {
        let s = Tally { up: 3, down: 1, ..Default::default() }.score();
        assert_eq!(s.votes, 4);
        assert!((s.average - 3.75).abs() < 1e-6);
        assert_eq!(Tally::default().score().votes, 0);
    }

    #[test]
    fn per_game_votes_win_over_entry_totals() {
        let file: ScoresFile = serde_json::from_str(
            r#"{
              "entries": { "ares": { "up": 1, "down": 9 }, "mm-recomp": { "up": 5, "down": 0 } },
              "games": { "n64/majoras-mask": {
                "ares": { "up": 8, "down": 0, "discussion": "D_1" },
                "mm-recomp": { "up": 0, "down": 0 }
              } }
            }"#,
        )
        .unwrap();
        let s = file.for_game("n64/majoras-mask");
        assert_eq!(s["ares"].votes, 8);
        assert_eq!(s["mm-recomp"].votes, 5, "no votes for this game falls back to the entry");
        assert_eq!(file.for_game("psx/other")["ares"].votes, 10);
        assert_eq!(file.discussion("n64/majoras-mask", "ares").as_deref(), Some("D_1"));
    }

    #[test]
    fn body_carries_a_machine_readable_marker() {
        let body = discussion_body("ares", "n64/majoras-mask", "Majora's Mask");
        let start = body.find(MARKER).unwrap() + MARKER.len();
        let end = body.rfind("-->").unwrap();
        let v: Value = serde_json::from_str(body[start..end].trim()).unwrap();
        assert_eq!(v["entry"], "ares");
        assert_eq!(v["game"], "n64/majoras-mask");
    }
}
