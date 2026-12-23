//! Setup profiles of projects: the ones Addons ship, and those in a project's own repository.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};
use tauri::{Emitter, Manager};

use crate::catalog::Manifest as Entry;
use crate::locks::{MutexExt, RwLockExt};

use super::fields::fill;
use super::{fetch, page, release_addon, releases};

/// The setup profile (recomplauncher.json) the entry's Addon keeps for its release, if any.
pub async fn addon_profile(m: &Entry) -> Option<Value> {
    let addon = release_addon(&m.addon)?;
    let url = addon.releases.as_ref()?.profile.clone()?;
    let v = fetch::json(&fetch::client(&addon), &addon, &fill(&url, m)).await.ok()??;
    // Quiver-style answers wrap the file as text.
    match v.get("text").and_then(Value::as_str) {
        Some(text) => serde_json::from_str(text).ok(),
        None => Some(v),
    }
}

/// Where a project keeps its own setup profile in its repository, when it does: RecompLauncher
/// projects may ship `recomplauncher.json` at the root of their repository instead of (or
/// before) any catalog copy. Read from the default branch on GitHub, Forgejo/Gitea and GitLab.
pub(super) fn repo_profile_url(m: &Entry) -> Option<String> {
    const FILE: &str = "recomplauncher.json";
    let s = &m.source;
    if s.page.is_some() {
        return None;
    }
    let repo = s.repo.trim_matches('/').trim_end_matches(".git");
    let part_ok = |p: &str| !p.is_empty() && p != "." && p != ".." && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let parts: Vec<&str> = repo.split('/').collect();
    // GitLab groups can nest; elsewhere it is exactly `owner/repo`.
    let shape_ok = parts.iter().all(|p| part_ok(p)) && if s.gitlab { parts.len() >= 2 } else { parts.len() == 2 };
    if !shape_ok {
        return None;
    }
    match (&s.forge, s.gitlab) {
        (Some(host), _) => host.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c)).then(|| format!("https://{host}/api/v1/repos/{repo}/raw/{FILE}")),
        (None, true) => Some(format!("https://gitlab.com/api/v4/projects/{}/repository/files/{FILE}/raw?ref=HEAD", parts.join("%2F"))),
        (None, false) => Some(format!("https://raw.githubusercontent.com/{repo}/HEAD/{FILE}")),
    }
}

/// Profiles read from repositories this session, by entry id (`None`: it has none).
static REPO_PROFILES: Mutex<Option<HashMap<String, Option<Value>>>> = Mutex::new(None);

/// The setup profile the project keeps in its own repository (format 1), if any. Read once
/// per session for each entry.
pub async fn repo_profile(m: &Entry) -> Option<Value> {
    if let Some(known) = REPO_PROFILES.locked().as_ref().and_then(|c| c.get(&m.id).cloned()) {
        return known;
    }
    let url = repo_profile_url(m)?;
    let found = async {
        let r = crate::http::client().get(&url).timeout(Duration::from_secs(20)).send().await.ok()?;
        if !r.status().is_success() {
            return None;
        }
        let v: Value = r.json().await.ok()?;
        (v.is_object() && v.get("format").and_then(Value::as_u64) == Some(1)).then_some(v)
    }
    .await;
    REPO_PROFILES.locked().get_or_insert_with(HashMap::new).insert(m.id.clone(), found.clone());
    found
}

/// The entry with the best setup profile Romora can find for it: its Addon's, else the one in
/// the project's repository.
pub async fn with_profile(mut m: Entry) -> Entry {
    if m.profile.is_none() {
        m.profile = repo_profile(&m).await;
    }
    m
}
