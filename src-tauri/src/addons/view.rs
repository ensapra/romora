//! Addons as Settings shows them.

use super::manifest::Capability;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::locks::{MutexExt, RwLockExt};

use super::{Addons, Loaded, entries, manifest, wallpapers};

/// What the player has filled in for one Addon setting. Secrets never come back: `set`
/// only says one is kept.
#[derive(Debug, Clone, Serialize)]
pub struct FieldView {
    pub id: String,
    pub label: String,
    pub kind: manifest::FieldKind,
    pub value: String,
    pub set: bool,
    pub required: bool,
}

/// The kinds of thing Addons list, as Settings names them.
pub const KINDS: [(&str, crate::catalog::Kind); 2] = [("ports", crate::catalog::Kind::Port), ("emulators", crate::catalog::Kind::Emulator)];

pub(super) fn kind_name(k: crate::catalog::Kind) -> &'static str {
    KINDS.iter().find(|(_, kind)| *kind == k).map(|(n, _)| *n).unwrap_or("ports")
}

/// An Addon's last catalog refresh, for Settings > Addons.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Report {
    pub entries: usize,
    /// Entries the Addon returned that Romora couldn't use.
    pub skipped: usize,
    /// Why, for the first few.
    pub problems: Vec<String>,
    /// Unix seconds of the last successful refresh.
    pub refreshed_at: Option<i64>,
    /// The last refresh used copies on disk because the source couldn't be reached.
    pub offline: bool,
    /// Why the last refresh failed. The last good catalog stays in use.
    pub error: Option<String>,
}

/// What Settings > Addons shows for one Addon.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub homepage: Option<String>,
    pub license: Option<String>,
    pub capabilities: Vec<Capability>,
    pub hosts: Vec<String>,
    pub enabled: bool,
    /// Came with Romora.
    pub default: bool,
    /// Where it was installed from.
    pub origin: String,
    pub report: Report,
    pub problem: Option<String>,
    /// Why the last automatic update failed; the version in use stays.
    pub update_error: Option<String>,
    pub refresh_hours: Option<u32>,
    /// What it gives: "ports" and/or "emulators" (what its catalog lists).
    pub provides: Vec<&'static str>,
    /// Its own settings, shown on its page in Settings.
    pub fields: Vec<FieldView>,
}

/// Every installed Addon, as Settings lists them.
pub(super) fn all_views(app: &AppHandle) -> Vec<View> {
    app.state::<Addons>().views()
}

/// What an Addon's catalog gives, from its last entries (both kinds before the first read).
pub(super) fn provides(l: &Loaded) -> Vec<&'static str> {
    let m = &l.pkg.manifest;
    let mut out: Vec<&'static str> = Vec::new();
    if m.lists() {
        let listed = |k: &crate::catalog::Kind| l.entries.iter().any(|e| e.kind == *k && !e.setup_only);
        let found: Vec<&'static str> = KINDS.iter().filter(|(_, k)| listed(k)).map(|(n, _)| *n).collect();
        out = if found.is_empty() { KINDS.iter().map(|(n, _)| *n).collect() } else { found };
    }
    if m.has(Capability::Covers) {
        out.push("covers");
    }
    if m.has(Capability::Wallpapers) { out.push("wallpapers"); }
    if m.has(Capability::Icons) {
        out.push("icons");
    }
    out
}
