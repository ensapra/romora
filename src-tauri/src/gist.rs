//! Settings sync: the player's preferences in a secret gist on their own GitHub account.
//!
//! The UI decides what goes in (only harmless preferences, optionally encrypted with a
//! passphrase before it leaves the device); this module only stores and fetches the text.
//! Nothing is written to the Romora repository.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State};

use crate::favourites::Favourites;

/// Name of the file inside the gist; also how Romora finds its gist again.
pub const FILE: &str = "romora-settings.json";

pub struct GistSync {
    path: PathBuf,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    /// The gist that holds the settings, once found or created.
    gist_id: Option<String>,
    /// Which GitHub account it belongs to, so switching accounts looks again.
    login: Option<String>,
}

impl GistSync {
    pub fn new(app: &AppHandle) -> Self {
        let dir = app.path().app_config_dir().expect("config dir");
        Self { path: dir.join("settings-sync.json") }
    }

    fn load(&self) -> Saved {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn save(&self, saved: &Saved) {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        if let Ok(text) = serde_json::to_string(saved) {
            std::fs::write(&self.path, text).ok();
        }
    }

    /// The id of Romora's gist on this account, if there is one.
    async fn find(&self, token: &str, login: &str) -> Result<Option<String>, String> {
        let saved = self.load();
        if saved.login.as_deref() == Some(login) && saved.gist_id.is_some() {
            return Ok(saved.gist_id);
        }
        for page in 1..=10 {
            let list: Vec<Value> = get(token, &format!("https://api.github.com/gists?per_page=100&page={page}")).await?;
            if let Some(g) = list.iter().find(|g| g["files"].get(FILE).is_some()) {
                let id = g["id"].as_str().map(str::to_string);
                self.save(&Saved { gist_id: id.clone(), login: Some(login.to_string()) });
                return Ok(id);
            }
            if list.len() < 100 {
                break;
            }
        }
        Ok(None)
    }
}

async fn get<T: serde::de::DeserializeOwned>(token: &str, url: &str) -> Result<T, String> {
    let r = crate::romm::http()
        .get(url)
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    check(&r)?;
    r.json().await.map_err(|e| e.to_string())
}

fn check(r: &reqwest::Response) -> Result<(), String> {
    match r.status().as_u16() {
        200..=299 => Ok(()),
        401 => Err("Your GitHub sign-in has expired. Sign in again.".into()),
        403 | 404 => Err("Romora may not use your gists yet. Sign out of GitHub and sign in again.".into()),
        s => Err(format!("GitHub refused settings sync ({s})")),
    }
}

/// The synced settings text, or nothing when this account has none yet.
#[tauri::command]
pub async fn settings_sync_pull(scores: State<'_, Favourites>, sync: State<'_, GistSync>) -> Result<Option<String>, String> {
    let (login, token) = scores.account()?;
    let Some(id) = sync.find(&token, &login).await? else { return Ok(None) };
    let gist: Value = match get(&token, &format!("https://api.github.com/gists/{id}")).await {
        Ok(g) => g,
        Err(_) => {
            // Deleted on GitHub: forget it and start over on the next push.
            sync.save(&Saved::default());
            return Ok(None);
        }
    };
    let file = &gist["files"][FILE];
    if file["truncated"] == true {
        return Err("Synced settings are too large".into());
    }
    Ok(file["content"].as_str().map(str::to_string))
}

/// Saves the settings text, creating a secret gist the first time.
#[tauri::command]
pub async fn settings_sync_push(
    scores: State<'_, Favourites>,
    sync: State<'_, GistSync>,
    content: String,
) -> Result<(), String> {
    if content.len() > 512 * 1024 {
        return Err("Settings are too large to sync".into());
    }
    let (login, token) = scores.account()?;
    let files = json!({ FILE: { "content": content } });
    let http = crate::romm::http();
    let mut existing = sync.find(&token, &login).await?;
    let r = loop {
        let req = match &existing {
            Some(id) => http.patch(format!("https://api.github.com/gists/{id}")).json(&json!({ "files": files })),
            None => http.post("https://api.github.com/gists").json(&json!({
                "description": "Romora settings (synced by the Romora app)",
                "public": false,
                "files": files,
            })),
        };
        let r = req
            .bearer_auth(&token)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| format!("Could not reach GitHub: {e}"))?;
        // The gist was deleted on GitHub: make a new one.
        if existing.is_some() && r.status() == reqwest::StatusCode::NOT_FOUND {
            sync.save(&Saved::default());
            existing = None;
            continue;
        }
        break r;
    };
    check(&r)?;
    let made: Value = r.json().await.map_err(|e| e.to_string())?;
    if let Some(id) = made["id"].as_str() {
        sync.save(&Saved { gist_id: Some(id.to_string()), login: Some(login) });
    }
    Ok(())
}
