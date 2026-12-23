//! The player's choices about Addons, kept in `addons.json`.

use std::collections::BTreeMap;

use super::manifest::Manifest;
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager};

use crate::locks::{MutexExt, RwLockExt};

use super::view::provides;
use super::{Loaded, app_version, manifest};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Prefs {
    /// Addon order: earlier ones are preferred when a project has several sources.
    #[serde(default)]
    order: Vec<String>,
    #[serde(default)]
    disabled: Vec<String>,
    /// Default Addons the player removed, so they aren't put back.
    #[serde(default)]
    removed: Vec<String>,
    /// Unix seconds of the last look for newer Addon versions.
    #[serde(default)]
    updates_checked_at: Option<i64>,
    /// Why the last automatic update of an Addon failed, by id.
    #[serde(default)]
    update_errors: BTreeMap<String, String>,
    /// The player's order per kind ("ports", "emulators"): earlier Addons are preferred when
    /// several list a project. Addons not in it follow, in install order.
    #[serde(default)]
    kind_order: BTreeMap<String, Vec<String>>,
    /// Each Addon's settings that aren't secret, by Addon then field id.
    #[serde(default)]
    fields: BTreeMap<String, BTreeMap<String, String>>,
    /// Addons already switched on by their `switch_on_once`.
    #[serde(default)]
    switched_on_once: Vec<String>,
    /// The app version that last opened the Addons. A different one reads every catalog again.
    #[serde(default)]
    app_version: Option<String>,
}

impl Prefs {
    /// Puts a newly installed Addon in the order: where the first Addon it replaces stood,
    /// else last.
    /// Switches on, once, an Addon whose default changed from off to on (`switch_on_once`).
    fn switch_on_once(&mut self, m: &Manifest) {
        if m.switch_on_once && !self.switched_on_once.contains(&m.id) {
            self.disabled.retain(|d| *d != m.id);
            self.switched_on_once.push(m.id.clone());
        }
    }

    fn place(&mut self, id: &str, replaces: &[String]) {
        if self.order.iter().any(|o| o == id) {
            return;
        }
        match replaces.iter().filter_map(|r| self.order.iter().position(|o| o == r)).min() {
            Some(at) => self.order.insert(at, id.to_string()),
            None => self.order.push(id.to_string()),
        }
        for list in self.kind_order.values_mut() {
            if let Some(at) = list.iter().position(|o| replaces.contains(o)) {
                if !list.iter().any(|o| o == id) {
                    list.insert(at, id.to_string());
                }
            }
        }
    }

    /// The Addons giving `kind`, in the player's order for it.
    fn ordered(&self, loaded: &[Loaded], kind: &str) -> Vec<String> {
        let gives: Vec<&String> = loaded
            .iter()
            .filter(|l| l.problem.is_none() && !self.disabled.contains(&l.pkg.manifest.id) && provides(l).contains(&kind))
            .map(|l| &l.pkg.manifest.id)
            .collect();
        let mut out: Vec<String> = self.kind_order.get(kind).into_iter().flatten().filter(|id| gives.contains(id)).cloned().collect();
        for id in &self.order {
            if gives.contains(&id) && !out.contains(id) {
                out.push(id.clone());
            }
        }
        out
    }
}
