//! Addons: where Romora's ports and emulators come from. Each Addon is a folder of its own
//! (an `addon.json` plus data and sandboxed scripts) that fetches a source's catalog and turns
//! it into entries; installing, verifying, launching, configuring and syncing saves stay
//! Romora's, shared by every Addon. The app knows no Addon by name: the default ones are just
//! Addons that come installed. See `docs/addons.md`.
//!
//! On disk: `<app data>/addons/<id>/` holds each installed Addon, `prefs.json` beside them the
//! player's choices; `<app cache>/addons/<id>/` its fetched responses, last good entries and
//! last report, so the catalog works offline and one Addon's failure leaves the rest alone.

mod catalogs;
mod commands;
mod directory;
pub mod fetch;
mod fields;
pub mod manifest;
pub mod merge;
pub mod package;
pub mod page;
pub mod pictures;
mod prefs;
mod profiles;
pub mod releases;
pub mod script;
mod view;
pub mod wallpapers;
#[cfg(test)]
mod tests;

pub use catalogs::{Firmware, read_catalog};
pub use commands::*;
pub use directory::*;
pub use profiles::{addon_profile, repo_profile, with_profile};
pub use view::{Report, View};
use catalogs::{cached_entries, retire, run_catalog, stale_if, starts_on};
use fields::{FIELD_VALUES, ROOT, context, fields_of, fill, script_text, secret_key, with_fields};
use manifest::{Capability, Manifest};
use package::Package;
use prefs::Prefs;
use view::{FieldView, KINDS, kind_name, provides};

use crate::locks::{MutexExt, RwLockExt};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::catalog::Manifest as Entry;

/// Tells the UI to load the Store again.
const CHANGED_EVENT: &str = "catalog-changed";
/// How often an open app looks whether a catalog is due.
const TICK: Duration = Duration::from_secs(20 * 60);
/// How often Addons look for a newer version of themselves.
const UPDATE_EVERY: i64 = 6 * 3600;
/// At most this many bad entries are named in an Addon's report.
const MAX_PROBLEMS: usize = 20;

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn app_version() -> semver::Version {
    semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(semver::Version::new(0, 0, 0))
}

/// The merged entries of every enabled Addon.
static MERGED: RwLock<Option<Arc<Vec<Entry>>>> = RwLock::new(None);
/// Enabled Addons that list releases themselves, by id.
static RELEASE_ADDONS: RwLock<Option<HashMap<String, Manifest>>> = RwLock::new(None);

pub fn entries() -> Arc<Vec<Entry>> {
    MERGED.read_locked().clone().unwrap_or_default()
}

pub fn lists_releases(addon: &str) -> bool {
    RELEASE_ADDONS.read_locked().as_ref().is_some_and(|m| m.contains_key(addon))
}

fn release_addon(addon: &str) -> Option<Manifest> {
    RELEASE_ADDONS.read_locked().as_ref()?.get(addon).cloned()
}

/// The entry's releases as its Addon lists them, or None when its Addon doesn't.
pub async fn addon_releases(m: &Entry) -> Option<Result<Vec<releases::Release>, String>> {
    let addon = release_addon(&m.addon)?;
    let spec = addon.releases.clone()?;
    Some(
        async {
            let http = fetch::client(&addon);
            let mut last = String::from("no address answered");
            for url in &spec.urls {
                match fetch::json(&http, &addon, &with_fields(&fill(url, m), &fields_of(&addon.id))).await {
                    Ok(Some(v)) => {
                        let source = script_text(&addon.id, &spec.script)?;
                        let entry = serde_json::to_value(m).map_err(|e| e.to_string())?;
                        let ctx = context(&addon);
                        let out = tauri::async_runtime::spawn_blocking(move || script::call(&source, "releases", vec![v, entry, ctx]))
                            .await
                            .map_err(|e| e.to_string())??;
                        return releases::from_script(out);
                    }
                    Ok(None) => return Ok(Vec::new()),
                    Err(e) => last = e,
                }
            }
            Err(format!("{}: {last}", addon.name))
        }
        .await,
    )
}

fn secrets(app: &AppHandle) -> Option<Arc<dyn crate::secrets::SecretStore>> {
    app.try_state::<crate::library::Library>().map(|l| l.secrets())
}

struct Loaded {
    pkg: Package,
    default: bool,
    entries: Vec<Entry>,
    firmware: Firmware,
    report: Report,
    /// Why it isn't running: incompatible, broken files, a failed update.
    problem: Option<String>,
}

pub struct Addons {
    app: AppHandle,
    root: PathBuf,
    cache: PathBuf,
    inner: Mutex<(Vec<Loaded>, Prefs)>,
    refreshing: tokio::sync::Mutex<()>,
}

impl Addons {
    pub fn new(app: &AppHandle) -> Self {
        let root = app.path().app_data_dir().expect("data dir").join("addons");
        let cache = app.path().app_cache_dir().expect("cache dir").join("addons");
        Self::open(app.clone(), root, cache)
    }

    fn open(app: AppHandle, root: PathBuf, cache: PathBuf) -> Self {
        std::fs::create_dir_all(&root).ok();
        *ROOT.write_locked() = Some(root.clone());
        let mut prefs: Prefs = fetch::read_json(&root.join("prefs.json")).unwrap_or_default();
        let defaults = package::bundled();
        // Settings from before an Addon existed, for `legacy_switch`.
        let settings = app.try_state::<crate::library::Library>().and_then(|l| serde_json::to_value(l.settings()).ok()).unwrap_or(Value::Null);
        // Default Addons: installed once, and brought up to the built-in version when that is
        // newer than the copy on disk (an app update carries fixes for offline players too).
        // An upgraded one (or every one, after an app update) reads its catalog again at the
        // first refresh, not when its old catalog would have been due (a week for hand-made lists).
        let mut upgraded = Vec::new();
        let new_app = prefs.app_version.as_deref() != Some(env!("CARGO_PKG_VERSION"));
        prefs.app_version = Some(env!("CARGO_PKG_VERSION").to_string());
        for pkg in &defaults {
            let id = &pkg.manifest.id;
            if prefs.removed.contains(id) {
                continue;
            }
            let have = package::load(&root.join(id)).ok().map(|p| p.manifest.version());
            let first = have.is_none() && !prefs.order.contains(id);
            if have.is_none_or(|v| v < pkg.manifest.version()) {
                match package::put(&root, pkg) {
                    Ok(_) => {
                        package::commit(&root, id);
                        upgraded.push(id.clone());
                    }
                    Err(e) => log::error!("Could not install the {id} Addon: {e}"),
                }
            }
            if first && !starts_on(&pkg.manifest, &settings) && !prefs.disabled.contains(id) {
                prefs.disabled.push(id.clone());
            }
            prefs.place(id, &pkg.manifest.replaces);
        }
        let mut loaded = Vec::new();
        for dir in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let name = dir.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !dir.path().is_dir() {
                continue;
            }
            match package::load(&dir.path()) {
                Ok(pkg) => {
                    let id = pkg.manifest.id.clone();
                    let cache_dir = cache.join(&id);
                    let problem = pkg.manifest.compatible(&app_version()).err();
                    if !prefs.order.contains(&id) {
                        prefs.order.push(id.clone());
                    }
                    prefs.switch_on_once(&pkg.manifest);
                    loaded.push(Loaded {
                        default: defaults.iter().any(|d| d.manifest.id == id),
                        entries: if problem.is_none() { cached_entries(&cache_dir, &id) } else { Vec::new() },
                        firmware: if problem.is_none() { fetch::read_json(&cache_dir.join("firmware.json")).unwrap_or_default() } else { Firmware::new() },
                        report: stale_if(fetch::read_json(&cache_dir.join("report.json")).unwrap_or_default(), new_app || upgraded.contains(&id)),
                        problem,
                        pkg,
                    });
                }
                Err(e) => log::error!("Skipping the Addon in {name}: {e}"),
            }
        }
        // An Addon that takes the place of older ones removes them.
        let replaced: Vec<String> = loaded.iter().flat_map(|l: &Loaded| l.pkg.manifest.replaces.clone()).collect();
        loaded.retain(|l| !replaced.contains(&l.pkg.manifest.id));
        for id in &replaced {
            retire(&root, &cache, &mut prefs, id);
        }
        prefs.order.retain(|id| loaded.iter().any(|l| l.pkg.manifest.id == *id));
        fetch::write_json(&root.join("prefs.json"), &prefs);
        let host = Self { app, root, cache, inner: Mutex::new((loaded, prefs)), refreshing: tokio::sync::Mutex::new(()) };
        host.publish();
        host
    }

    /// Refreshes due catalogs now and then, for as long as the app runs.
    pub fn start(app: &AppHandle) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                app.state::<Addons>().auto_update(false).await;
                app.state::<Addons>().refresh_due(false).await;
                tokio::time::sleep(TICK).await;
            }
        });
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (Vec<Loaded>, Prefs)> {
        self.inner.locked()
    }

    fn save_prefs(&self, prefs: &Prefs) {
        fetch::write_json(&self.root.join("prefs.json"), prefs);
    }

    /// Merges the enabled Addons' entries and makes them what the app reads.
    fn publish(&self) {
        let ids: Vec<String> = self.lock().0.iter().map(|l| l.pkg.manifest.id.clone()).collect();
        let values = ids.into_iter().map(|id| { let v = self.field_values(&id); (id, v) }).collect();
        *FIELD_VALUES.write_locked() = Some(values);
        let choices = source_choices(&self.app);
        let platform = crate::catalog::current_platform();
        let (merged, release_addons) = {
            let guard = self.lock();
            let (loaded, prefs) = &*guard;
            let mut active: Vec<&Loaded> = loaded.iter().filter(|l| l.problem.is_none() && !prefs.disabled.contains(&l.pkg.manifest.id)).collect();
            active.sort_by_key(|l| prefs.order.iter().position(|o| *o == l.pkg.manifest.id).unwrap_or(usize::MAX));
            let listed: Vec<merge::Listed> = active
                .iter()
                .map(|l| merge::Listed { addon: &l.pkg.manifest.id, name: &l.pkg.manifest.name, entries: &l.entries, lists: l.pkg.manifest.lists(), firmware: &l.firmware })
                .collect();
            let ranks: BTreeMap<&str, Vec<String>> = KINDS.iter().map(|(n, _)| (*n, prefs.ordered(loaded, n))).collect();
            let rank = |i: usize, k: crate::catalog::Kind| {
                let id = listed[i].addon;
                ranks.get(kind_name(k)).and_then(|o| o.iter().position(|x| x == id)).unwrap_or(usize::MAX - listed.len() + i)
            };
            let merged = merge::merge_ranked(&listed, &rank, &choices, platform);
            let rel: HashMap<String, Manifest> = active
                .iter()
                .filter(|l| l.pkg.manifest.has(Capability::Releases))
                .map(|l| (l.pkg.manifest.id.clone(), l.pkg.manifest.clone()))
                .collect();
            wallpapers::set(&prefs.ordered(loaded, "wallpapers").into_iter().filter_map(|id| active.iter().find(|l| l.pkg.manifest.id == id).map(|l| l.pkg.manifest.clone())).collect::<Vec<_>>());
            pictures::set(&active.iter().map(|l| &l.pkg).collect::<Vec<_>>());
            (merged, rel)
        };
        *RELEASE_ADDONS.write_locked() = Some(release_addons);
        *MERGED.write_locked() = Some(Arc::new(merged));
        self.app.emit(CHANGED_EVENT, ()).ok();
    }

    /// Refreshes every enabled Addon whose catalog is due (all of them with `force`). Each runs
    /// on its own: one failing leaves the others' catalogs in place.
    pub async fn refresh_due(&self, force: bool) {
        self.refresh(force, None).await
    }

    /// Reads one Addon's catalog now (after its settings changed).
    pub async fn refresh_one(&self, id: &str) {
        self.publish();
        self.refresh(true, Some(id)).await
    }

    async fn refresh(&self, force: bool, only: Option<&str>) {
        let _one_at_a_time = self.refreshing.lock().await;
        let due: Vec<Package> = {
            let guard = self.lock();
            let (loaded, prefs) = &*guard;
            loaded
                .iter()
                .filter(|l| l.problem.is_none() && !prefs.disabled.contains(&l.pkg.manifest.id))
                .filter(|l| {
                    let every = l.pkg.manifest.catalog.as_ref().map_or(0, |c| c.refresh_hours as i64 * 3600);
                    force || l.report.refreshed_at.is_none_or(|t| now() - t >= every) || l.report.error.is_some()
                })
                .filter(|l| l.pkg.manifest.catalog.is_some() && only.is_none_or(|o| o == l.pkg.manifest.id))
                .map(|l| l.pkg.clone())
                .collect()
        };
        if due.is_empty() {
            return;
        }
        let runs = due.into_iter().map(|pkg| {
            let cache = self.cache.join(&pkg.manifest.id);
            async move {
                let id = pkg.manifest.id.clone();
                let out = run_catalog(&pkg, &cache).await;
                (id, out)
            }
        });
        let results = futures_util::future::join_all(runs).await;
        {
            let mut guard = self.lock();
            for (id, out) in results {
                let Some(l) = guard.0.iter_mut().find(|l| l.pkg.manifest.id == id) else { continue };
                let cache = self.cache.join(&id);
                match out {
                    Ok((entries, firmware, report)) => {
                        fetch::write_json(&cache.join("entries.json"), &entries);
                        fetch::write_json(&cache.join("firmware.json"), &firmware);
                        l.entries = entries;
                        l.firmware = firmware;
                        l.report = report;
                    }
                    Err(e) => {
                        log::warn!("The {id} Addon could not refresh its catalog: {e}");
                        l.report.error = Some(e);
                    }
                }
                fetch::write_json(&cache.join("report.json"), &l.report);
            }
        }
        self.publish();
    }

    pub fn views(&self) -> Vec<View> {
        let guard = self.lock();
        let (loaded, prefs) = &*guard;
        let mut views: Vec<View> = loaded
            .iter()
            .map(|l| {
                let m = &l.pkg.manifest;
                View {
                    id: m.id.clone(),
                    name: m.name.clone(),
                    version: m.version.clone(),
                    description: m.description.clone(),
                    author: m.author.clone(),
                    homepage: m.homepage.clone(),
                    license: m.license.clone(),
                    capabilities: m.capabilities.clone(),
                    hosts: m.hosts.clone(),
                    enabled: !prefs.disabled.contains(&m.id),
                    default: l.default,
                    origin: l.pkg.origin.clone(),
                    report: l.report.clone(),
                    problem: l.problem.clone(),
                    update_error: prefs.update_errors.get(&m.id).cloned(),
                    refresh_hours: m.catalog.as_ref().map(|c| c.refresh_hours),
                    provides: provides(l),
                    fields: self.field_views(m, prefs),
                }
            })
            .collect();
        views.sort_by_key(|v| prefs.order.iter().position(|o| *o == v.id).unwrap_or(usize::MAX));
        views
    }

    pub fn set_enabled(&self, id: &str, on: bool) -> Result<(), String> {
        {
            let mut guard = self.lock();
            let (loaded, prefs) = &mut *guard;
            if !loaded.iter().any(|l| l.pkg.manifest.id == id) {
                return Err(format!("No Addon {id}"));
            }
            prefs.disabled.retain(|d| d != id);
            if !on {
                prefs.disabled.push(id.to_string());
            }
            self.save_prefs(prefs);
        }
        self.publish();
        Ok(())
    }

    /// The Addons giving `kind` ("ports" or "emulators"), in the order they're preferred.
    pub fn order(&self, kind: &str) -> Vec<String> {
        let guard = self.lock();
        guard.1.ordered(&guard.0, kind)
    }

    /// Moves an Addon earlier (`up`) or later among those giving `kind`.
    pub fn move_in(&self, kind: &str, id: &str, up: bool) -> Result<Vec<String>, String> {
        if kind != "wallpapers" && !KINDS.iter().any(|(n, _)| *n == kind) {
            return Err(format!("Addons don't give {kind}"));
        }
        {
            let mut guard = self.lock();
            let (loaded, prefs) = &mut *guard;
            let mut list = prefs.ordered(loaded, kind);
            let i = list.iter().position(|o| o == id).ok_or_else(|| format!("{id} doesn't give {kind}"))?;
            if let Some(j) = if up { i.checked_sub(1) } else { Some(i + 1).filter(|j| *j < list.len()) } {
                list.swap(i, j);
            }
            prefs.kind_order.insert(kind.to_string(), list);
            let p = prefs.clone();
            self.save_prefs(&p);
        }
        self.publish();
        Ok(self.order(kind))
    }

    fn field_views(&self, m: &Manifest, prefs: &Prefs) -> Vec<FieldView> {
        let store = secrets(&self.app);
        m.fields
            .iter()
            .map(|f| {
                let secret = f.kind == manifest::FieldKind::Secret;
                let value = if secret { String::new() } else { prefs.fields.get(&m.id).and_then(|v| v.get(&f.id)).cloned().unwrap_or_default() };
                let set = if secret { store.as_ref().is_some_and(|s| s.get(&secret_key(&m.id, &f.id)).ok().flatten().is_some()) } else { !value.is_empty() };
                FieldView { id: f.id.clone(), label: f.label.clone(), kind: f.kind, value, set, required: f.required }
            })
            .collect()
    }

    /// Every setting of an Addon, secrets included, for its scripts and request addresses.
    fn field_values(&self, id: &str) -> serde_json::Map<String, Value> {
        let guard = self.lock();
        let Some(l) = guard.0.iter().find(|l| l.pkg.manifest.id == id) else { return Default::default() };
        let store = secrets(&self.app);
        l.pkg
            .manifest
            .fields
            .iter()
            .map(|f| {
                let v = if f.kind == manifest::FieldKind::Secret {
                    store.as_ref().and_then(|s| s.get(&secret_key(id, &f.id)).ok().flatten()).unwrap_or_default()
                } else {
                    guard.1.fields.get(id).and_then(|v| v.get(&f.id)).cloned().unwrap_or_default()
                };
                (f.id.clone(), Value::String(v))
            })
            .collect()
    }

    /// Saves one of an Addon's settings; a secret goes to the keychain, an empty one is cleared.
    pub fn set_field(&self, id: &str, field: &str, value: &str) -> Result<(), String> {
        let mut guard = self.lock();
        let (loaded, prefs) = &mut *guard;
        let l = loaded.iter().find(|l| l.pkg.manifest.id == id).ok_or_else(|| format!("No Addon {id}"))?;
        let f = l.pkg.manifest.fields.iter().find(|f| f.id == field).ok_or_else(|| format!("{id} has no setting {field}"))?;
        let value = if f.kind == manifest::FieldKind::Secret { value.to_string() } else { value.trim().to_string() };
        if f.kind == manifest::FieldKind::Url && !value.is_empty() && !value.starts_with("https://") && !value.starts_with("http://") {
            return Err(format!("{} must start with https://", f.label));
        }
        if f.kind == manifest::FieldKind::Secret {
            let store = secrets(&self.app).ok_or("The keychain isn't available")?;
            if value.is_empty() { store.delete(&secret_key(id, field))? } else { store.set(&secret_key(id, field), &value)? }
        } else {
            let map = prefs.fields.entry(id.to_string()).or_default();
            if value.is_empty() { map.remove(field); } else { map.insert(field.to_string(), value); }
        }
        let p = prefs.clone();
        drop(guard);
        self.save_prefs(&p);
        Ok(())
    }

    /// Installs (or replaces) an Addon, then reads its catalog. A replacement that can't
    /// read its catalog is rolled back to the version before it.
    pub async fn install(&self, pkg: Package) -> Result<View, String> {
        pkg.manifest.compatible(&app_version())?;
        let id = pkg.manifest.id.clone();
        let cache = self.cache.join(&id);
        package::put(&self.root, &pkg)?;
        let had = self.lock().0.iter().any(|l| l.pkg.manifest.id == id);
        let result = if pkg.manifest.catalog.is_some() { run_catalog(&pkg, &cache).await.map(Some) } else { Ok(None) };
        let (entries, firmware, report) = match result {
            Ok(Some(out)) => out,
            Ok(None) => (Vec::new(), Firmware::new(), Report::default()),
            Err(e) if had => {
                package::rollback(&self.root, &id);
                return Err(format!("{} {} could not read its catalog, so the version you had stays: {e}", pkg.manifest.name, pkg.manifest.version));
            }
            Err(e) => {
                // A new Addon whose source is down still installs; its catalog comes later.
                (Vec::new(), Firmware::new(), Report { error: Some(e), ..Report::default() })
            }
        };
        package::commit(&self.root, &id);
        fetch::write_json(&cache.join("entries.json"), &entries);
        fetch::write_json(&cache.join("firmware.json"), &firmware);
        fetch::write_json(&cache.join("report.json"), &report);
        {
            let mut guard = self.lock();
            let (loaded, prefs) = &mut *guard;
            let default = package::bundled().iter().any(|d| d.manifest.id == id);
            let replaces = pkg.manifest.replaces.clone();
            loaded.retain(|l| l.pkg.manifest.id != id && !replaces.contains(&l.pkg.manifest.id));
            loaded.push(Loaded { pkg, default, entries, firmware, report, problem: None });
            prefs.place(&id, &replaces);
            prefs.switch_on_once(&loaded.last().expect("just pushed").pkg.manifest);
            for r in &replaces {
                retire(&self.root, &self.cache, prefs, r);
            }
            prefs.removed.retain(|r| *r != id);
            prefs.update_errors.remove(&id);
            let p = prefs.clone();
            self.save_prefs(&p);
        }
        self.publish();
        self.views().into_iter().find(|v| v.id == id).ok_or_else(|| "installed, but not loaded".into())
    }

    /// Removes an Addon. Installed games, saves and settings stay; only what it listed goes.
    pub fn remove(&self, id: &str) -> Result<(), String> {
        {
            let mut guard = self.lock();
            let (loaded, prefs) = &mut *guard;
            let l = loaded.iter().position(|l| l.pkg.manifest.id == id).ok_or_else(|| format!("No Addon {id}"))?;
            let loaded_fields: Vec<String> = loaded[l].pkg.manifest.fields.iter().map(|f| f.id.clone()).collect();
            if loaded[l].default && !prefs.removed.contains(&id.to_string()) {
                prefs.removed.push(id.to_string());
            }
            loaded.remove(l);
            prefs.order.retain(|o| o != id);
            prefs.disabled.retain(|o| o != id);
            prefs.update_errors.remove(id);
            for list in prefs.kind_order.values_mut() {
                list.retain(|o| o != id);
            }
            prefs.fields.remove(id);
            if let Some(store) = secrets(&self.app) {
                for f in &loaded_fields {
                    store.delete(&secret_key(id, f)).ok();
                }
            }
            let p = prefs.clone();
            self.save_prefs(&p);
        }
        std::fs::remove_dir_all(self.root.join(id)).map_err(|e| e.to_string())?;
        std::fs::remove_dir_all(self.cache.join(id)).ok();
        self.publish();
        Ok(())
    }

    /// Where to look for a newer version of an installed Addon.
    fn update_url(&self, id: &str) -> Option<String> {
        let guard = self.lock();
        let l = guard.0.iter().find(|l| l.pkg.manifest.id == id)?;
        l.pkg.manifest.update.clone().or_else(|| Some(l.pkg.origin.clone()).filter(|o| o.starts_with("https://")))
    }

    /// Brings every Addon that says where it is published up to its newest compatible version,
    /// at most every `UPDATE_EVERY` (now with `force`). Addons ship inside the app, so this is
    /// how a fix to one reaches players without an app release. The new version goes through
    /// the same checks as any install, and one that can't read its source leaves the old one in
    /// place. A version the player went back from is not installed again by itself.
    pub async fn auto_update(&self, force: bool) {
        let (due, ids) = {
            let guard = self.lock();
            let due = force || guard.1.updates_checked_at.is_none_or(|t| now() - t >= UPDATE_EVERY);
            let ids: Vec<(String, semver::Version)> = guard.0.iter().map(|l| (l.pkg.manifest.id.clone(), l.pkg.manifest.version())).collect();
            (due, ids)
        };
        if !due {
            return;
        }
        let mut errors = BTreeMap::new();
        for (id, have) in ids {
            let Some(url) = self.update_url(&id) else { continue };
            let Ok(u) = manifest::https(&url) else { continue };
            let text = match crate::http::client().get(u).timeout(Duration::from_secs(20)).send().await {
                Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
                _ => continue,
            };
            let Ok(m) = Manifest::parse(&text) else { continue };
            if m.id != id || m.version() <= have || m.compatible(&app_version()).is_err() {
                continue;
            }
            let result = match package::from_url(&url).await {
                Ok(pkg) if pkg.manifest.id == id => self.install(Package { origin: url, ..pkg }).await.map(|_| ()),
                Ok(pkg) => Err(format!("{url} is the {} Addon, not {id}", pkg.manifest.id)),
                Err(e) => Err(e),
            };
            match result {
                Ok(()) => log::info!("Updated the {id} Addon to {}", m.version),
                Err(e) => {
                    log::warn!("Could not update the {id} Addon to {}: {e}", m.version);
                    errors.insert(id, format!("Couldn't update to {}: {e}", m.version));
                }
            }
        }
        let mut guard = self.lock();
        guard.1.updates_checked_at = Some(now());
        guard.1.update_errors = errors;
        let p = guard.1.clone();
        self.save_prefs(&p);
    }

}

fn source_choices(app: &AppHandle) -> BTreeMap<String, String> {
    app.try_state::<crate::library::Library>().map(|l| l.settings().source_choices).unwrap_or_default()
}

