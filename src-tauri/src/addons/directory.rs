//! Browse Addons: every Addon in Romora's repository, read live.

use std::time::Duration;

use super::manifest::{Capability, Manifest};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{Emitter, Manager};

use crate::locks::{MutexExt, RwLockExt};

use super::{Addons, app_version};

/// The Addons in Romora's repository, listed live for Browse Addons.
const REPO_ADDONS: &str = "https://api.github.com/repos/ensapra/romora/contents/addons?ref=main";

/// Where each of them publishes its addon.json.
const REPO_ADDON_JSON: &str = "https://raw.githubusercontent.com/ensapra/romora/main/addons/{id}/addon.json";

/// One Addon in Romora's repository, for Browse Addons.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Listing {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub version: String,
    /// What to install it from: its addon.json.
    pub from: String,
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    /// Whether it lists ports and emulators, or only fills in setup for what others list.
    pub lists: bool,
    /// Why this Romora can't use it, if it can't.
    pub problem: Option<String>,
}

/// Every Addon in Romora's repository right now, read and checked live: what is merged to
/// main shows up without an app release or a hand-kept list.
#[tauri::command]
pub async fn addon_directory() -> Result<Vec<Listing>, String> {
    let http = crate::http::client();
    let r = http
        .get(REPO_ADDONS)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("GitHub answered {} for the list of Addons", r.status()));
    }
    #[derive(Deserialize)]
    struct Item {
        name: String,
        #[serde(rename = "type")]
        kind: String,
    }
    let items: Vec<Item> = r.json().await.map_err(|e| e.to_string())?;
    let ids: Vec<String> = items.into_iter().filter(|i| i.kind == "dir" && i.name != "schema" && !i.name.starts_with('.')).map(|i| i.name).collect();
    let reads = ids.into_iter().map(|id| {
        let http = http.clone();
        async move {
        let from = REPO_ADDON_JSON.replace("{id}", &id);
        let text = http.get(&from).timeout(Duration::from_secs(20)).send().await.ok()?.error_for_status().ok()?.text().await.ok()?;
        Some(listing(&from, &text))
        }
    });
    let mut out: Vec<Listing> = futures_util::future::join_all(reads).await.into_iter().flatten().collect();
    out.sort_by(|a, b| b.lists.cmp(&a.lists).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

/// A directory line for one addon.json; a broken one is still shown, with why.
pub(super) fn listing(from: &str, text: &str) -> Listing {
    match Manifest::parse(text) {
        Ok(m) => Listing {
            problem: m.compatible(&app_version()).err(),
            lists: m.lists(),
            id: m.id,
            name: m.name,
            description: m.description,
            version: m.version,
            from: from.to_string(),
            capabilities: m.capabilities,
        },
        Err(e) => {
            let id = from.rsplit('/').nth(1).unwrap_or_default().to_string();
            Listing { name: id.clone(), id, description: String::new(), version: String::new(), from: from.to_string(), capabilities: Vec::new(), lists: false, problem: Some(e) }
        }
    }
}
