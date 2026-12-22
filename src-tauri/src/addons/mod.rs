//! Addons: where Romora's ports and emulators come from. Each Addon is a folder of its own
//! (an `addon.json` plus data and sandboxed scripts) that fetches a source's catalog and turns
//! it into entries; installing, verifying, launching, configuring and syncing saves stay
//! Romora's, shared by every Addon. The app knows no Addon by name: the default ones are just
//! Addons that come installed. See `docs/addons.md`.
//!
//! On disk: `<app data>/addons/<id>/` holds each installed Addon, `prefs.json` beside them the
//! player's choices; `<app cache>/addons/<id>/` its fetched responses, last good entries and
//! last report, so the catalog works offline and one Addon's failure leaves the rest alone.

pub mod fetch;
pub mod manifest;
pub mod merge;
pub mod package;
pub mod page;
pub mod pictures;
pub mod wallpapers;
pub mod releases;
pub mod script;

use crate::locks::{MutexExt, RwLockExt};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::catalog::Manifest as Entry;
use manifest::{Capability, Manifest};
use package::Package;

/// Tells the UI to load the Store again.
const CHANGED_EVENT: &str = "catalog-changed";
/// How often an open app looks whether a catalog is due.
const TICK: Duration = Duration::from_secs(20 * 60);
/// The Addons in Romora's repository, listed live for Browse Addons.
const REPO_ADDONS: &str = "https://api.github.com/repos/ensapra/romora/contents/addons?ref=main";
/// Where each of them publishes its addon.json.
const REPO_ADDON_JSON: &str = "https://raw.githubusercontent.com/ensapra/romora/main/addons/{id}/addon.json";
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

// ---------------------------------------------------------------------------
// What the rest of the app reads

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

fn fill(template: &str, m: &Entry) -> String {
    let enc = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.~".contains(c) { c.to_string() } else { format!("%{:02X}", c as u32 & 0xff) }).collect::<String>();
    template.replace("{source_id}", &enc(&m.source_id)).replace("{repo}", &m.source.repo)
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
fn repo_profile_url(m: &Entry) -> Option<String> {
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

/// Where installed Addons' files live, for scripts read at release time.
static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);

fn script_text(addon: &str, file: &str) -> Result<String, String> {
    let root = ROOT.read_locked().clone().ok_or("Addons are not loaded")?;
    std::fs::read_to_string(root.join(addon).join(file)).map_err(|e| format!("{addon}/{file}: {e}"))
}

/// Each Addon's settings as its scripts and requests get them, kept current by `publish`.
static FIELD_VALUES: RwLock<Option<HashMap<String, serde_json::Map<String, Value>>>> = RwLock::new(None);

fn fields_of(addon: &str) -> serde_json::Map<String, Value> {
    FIELD_VALUES.read_locked().as_ref().and_then(|f| f.get(addon).cloned()).unwrap_or_default()
}

fn context(addon: &Manifest) -> Value {
    json!({ "app_version": env!("CARGO_PKG_VERSION"), "addon_version": addon.version, "api": manifest::API, "fields": fields_of(&addon.id) })
}

/// A request address with the Addon's settings filled in (`{field:<id>}`, URL-encoded).
fn with_fields(url: &str, fields: &serde_json::Map<String, Value>) -> String {
    let mut out = url.to_string();
    for (id, v) in fields {
        let v = v.as_str().unwrap_or_default();
        let enc: String = v.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        out = out.replace(&format!("{{field:{id}}}"), &enc);
    }
    out
}

// ---------------------------------------------------------------------------
// The host

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Prefs {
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

fn kind_name(k: crate::catalog::Kind) -> &'static str {
    KINDS.iter().find(|(_, kind)| *kind == k).map(|(n, _)| *n).unwrap_or("ports")
}

fn secret_key(addon: &str, field: &str) -> String {
    format!("addon:{addon}:{field}")
}

fn secrets(app: &AppHandle) -> Option<Arc<dyn crate::secrets::SecretStore>> {
    app.try_state::<crate::library::Library>().map(|l| l.secrets())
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

/// Known BIOS and firmware dumps by console (RomM slug).
pub type Firmware = BTreeMap<String, Vec<crate::catalog::KnownFile>>;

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
fn all_views(app: &AppHandle) -> Vec<View> {
    app.state::<Addons>().views()
}

/// What an Addon's catalog gives, from its last entries (both kinds before the first read).
fn provides(l: &Loaded) -> Vec<&'static str> {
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

    /// The installed ports and emulators that only this Addon lists: they stay installed and
    /// playable with what Romora already set up, but can't be updated or reinstalled.
    pub fn removal_impact(&self, id: &str) -> Vec<String> {
        let installed = crate::apps::installed_in(&crate::apps::app_dirs(&self.app.state::<crate::library::Library>()));
        let all = entries();
        installed
            .into_iter()
            .filter_map(|(_, i)| {
                let m = all.iter().find(|m| m.id == i.id)?;
                (m.sources.len() == 1 && m.sources[0].addon == id).then(|| m.name.clone())
            })
            .collect()
    }
}

/// Whether a default Addon starts switched on when Romora first installs it: as the setting it
/// took over was (`legacy_switch`), else unless it `starts_off`.
fn starts_on(m: &Manifest, settings: &Value) -> bool {
    m.legacy_switch.as_ref().and_then(|k| settings.get(k)).and_then(Value::as_bool).unwrap_or(!m.starts_off)
}

/// `report` with its last refresh forgotten when `upgraded`, so the new version's catalog is
/// read at the next refresh instead of the old version's entries staying until it is due.
fn stale_if(mut report: Report, upgraded: bool) -> Report {
    if upgraded {
        report.refreshed_at = None;
    }
    report
}

/// Removes an Addon another one replaced: its folder, cache and every choice naming it.
fn retire(root: &Path, cache: &Path, prefs: &mut Prefs, id: &str) {
    if root.join(id).is_dir() {
        match std::fs::remove_dir_all(root.join(id)) {
            Ok(()) => log::info!("Removed the {id} Addon: another Addon replaces it"),
            Err(e) => log::error!("Could not remove the replaced {id} Addon: {e}"),
        }
    }
    std::fs::remove_dir_all(cache.join(id)).ok();
    prefs.order.retain(|o| o != id);
    prefs.disabled.retain(|o| o != id);
    prefs.update_errors.remove(id);
    for list in prefs.kind_order.values_mut() {
        list.retain(|o| o != id);
    }
}

fn cached_entries(cache: &Path, addon: &str) -> Vec<Entry> {
    // Read back through the same checks, in case the copy on disk was edited.
    let Some(Value::Array(items)) = fetch::read_json::<Value>(&cache.join("entries.json")) else { return Vec::new() };
    items
        .into_iter()
        .filter_map(|mut v| {
            if let Some(o) = v.as_object_mut() {
                let sid = o.get("source_id").cloned().unwrap_or(Value::Null);
                o.insert("id".into(), sid);
            }
            Entry::from_addon(v, addon).ok()
        })
        .collect()
}

/// Runs an Addon's catalog: fetch, script, check every entry.
async fn run_catalog(pkg: &Package, cache: &Path) -> Result<(Vec<Entry>, Firmware, Report), String> {
    let m = &pkg.manifest;
    let spec = m.catalog.as_ref().ok_or("has no catalog")?;
    let http = fetch::client(m);
    let mut responses = serde_json::Map::new();
    let mut offline = false;
    let mut fetch_error = None;
    let fields = fields_of(&m.id);
    for req in &spec.requests {
        let mut req = req.clone();
        req.urls = req.urls.iter().map(|u| with_fields(u, &fields)).collect();
        let req = &req;
        let f = fetch::request(&http, m, req, cache).await.map_err(|e| format!("{}: {e}", req.id))?;
        offline |= f.offline;
        if f.error.is_some() {
            fetch_error = f.error;
        }
        responses.insert(req.id.clone(), f.value);
    }
    let source = pkg.clone();
    let (entries, firmware, mut report) = tauri::async_runtime::spawn_blocking(move || read_catalog_full(&source, responses))
        .await
        .map_err(|e| format!("script: {e}"))??;
    report.offline = offline;
    report.error = fetch_error.filter(|_| offline);
    Ok((entries, firmware, report))
}

/// Turns an Addon's fetched responses (by request id) into checked entries.
pub fn read_catalog(pkg: &Package, responses: serde_json::Map<String, Value>) -> Result<(Vec<Entry>, Report), String> {
    read_catalog_full(pkg, responses).map(|(entries, _, report)| (entries, report))
}

/// Entries, plus the firmware lists a profiles Addon may give: the script returns either an
/// array of entries or `{ entries, firmware: { <console>: [{ name, size, md5 }] } }`.
pub fn read_catalog_full(pkg: &Package, mut responses: serde_json::Map<String, Value>) -> Result<(Vec<Entry>, Firmware, Report), String> {
    let m = &pkg.manifest;
    let spec = m.catalog.as_ref().ok_or("has no catalog")?;
    if let Some(data) = &spec.data {
        let bytes = pkg.files.get(data).ok_or_else(|| format!("{data} is missing"))?;
        responses.insert("data".into(), serde_json::from_slice(bytes).map_err(|e| format!("{data}: {e}"))?);
    }
    let out = match &spec.script {
        Some(file) => {
            let source = String::from_utf8_lossy(pkg.files.get(file).ok_or_else(|| format!("{file} is missing"))?).into_owned();
            script::call(&source, "catalog", vec![Value::Object(responses), context(m)])?
        }
        None if responses.len() == 1 => responses.into_iter().next().map(|(_, v)| v).unwrap_or_default(),
        None => return Err("several responses need a script to combine them".into()),
    };
    let (items, firmware) = match out {
        Value::Array(items) => (items, Firmware::new()),
        Value::Object(mut o) => {
            let items = match o.remove("entries") {
                Some(Value::Array(a)) => a,
                None | Some(Value::Null) => Vec::new(),
                Some(_) => return Err("`entries` must be an array".into()),
            };
            (items, firmware_from(o.remove("firmware").unwrap_or(Value::Null))?)
        }
        _ => return Err("the catalog must be an array of entries".into()),
    };
    let mut report = Report { refreshed_at: Some(now()), ..Report::default() };
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        match Entry::from_addon(item, &m.id) {
            Ok(e) => entries.push(e),
            Err(e) => {
                report.skipped += 1;
                if report.problems.len() < MAX_PROBLEMS {
                    report.problems.push(e);
                }
            }
        }
    }
    report.entries = entries.len() + firmware.values().map(Vec::len).sum::<usize>();
    Ok((entries, firmware, report))
}

/// Checks a firmware list: console names become RomM slugs, names must be plain file names and
/// checksums hex.
fn firmware_from(v: Value) -> Result<Firmware, String> {
    let Value::Object(by_console) = v else {
        return if v.is_null() { Ok(Firmware::new()) } else { Err("`firmware` must map consoles to lists".into()) };
    };
    let mut out = Firmware::new();
    for (console, files) in by_console {
        let slug = crate::platforms::slug_for_folder(&console);
        let files: Vec<crate::catalog::KnownFile> = serde_json::from_value(files).map_err(|e| format!("firmware.{console}: {e}"))?;
        for f in files {
            let plain = !f.name.is_empty() && f.name.len() <= 200 && !f.name.contains(['/', '\\']) && f.name != "..";
            let md5_ok = f.md5.as_ref().is_none_or(|m| m.len() == 32 && m.chars().all(|c| c.is_ascii_hexdigit()));
            if plain && md5_ok {
                out.entry(slug.clone()).or_default().push(crate::catalog::KnownFile { md5: f.md5.map(|m| m.to_ascii_lowercase()), ..f });
            }
        }
    }
    Ok(out)
}

fn source_choices(app: &AppHandle) -> BTreeMap<String, String> {
    app.try_state::<crate::library::Library>().map(|l| l.settings().source_choices).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Commands

#[tauri::command]
pub fn addons_list(app: AppHandle) -> Vec<View> {
    all_views(&app)
}

/// Where to find pictures of games (box art or title screens), from the covers Addons in use:
/// for each query, addresses to try, best first.
#[tauri::command]
pub fn addon_covers(queries: Vec<pictures::CoverQuery>) -> Vec<Vec<String>> {
    queries.iter().take(500).map(|q| pictures::cover_urls(q).into_iter().map(|(_, u)| u).collect()).collect()
}

#[tauri::command]
pub fn addon_set_enabled(app: AppHandle, id: String, on: bool) -> Result<Vec<View>, String> {
    app.state::<Addons>().set_enabled(&id, on)?;
    Ok(all_views(&app))
}

/// One Addon or source in a per-kind order list.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OrderItem {
    pub id: String,
    pub name: String,
}

/// Who gives one kind of thing, in the order they're asked (first wins): ports and emulators
/// from Addons, games from the library sources, BIOS from RomM or the BIOS folder, covers
/// from beside the game, RomM or libretro thumbnails.
#[tauri::command]
pub fn addon_order(app: AppHandle, kind: String) -> Result<Vec<OrderItem>, String> {
    match kind.as_str() {
        "ports" | "emulators" | "wallpapers" => {
            let addons = app.state::<Addons>();
            let names: HashMap<String, String> = addons.views().into_iter().map(|v| (v.id, v.name)).collect();
            Ok(addons.order(&kind).into_iter().map(|id| OrderItem { name: names.get(&id).cloned().unwrap_or_else(|| id.clone()), id }).collect())
        }
        _ => crate::library::order::list(&app.state::<crate::library::Library>(), &kind),
    }
}

#[tauri::command]
pub fn addon_order_move(app: AppHandle, kind: String, id: String, up: bool) -> Result<Vec<OrderItem>, String> {
    match kind.as_str() {
        "ports" | "emulators" | "wallpapers" => {
            app.state::<Addons>().move_in(&kind, &id, up)?;
            addon_order(app, kind)
        }
        _ => {
            let lib = app.state::<crate::library::Library>();
            crate::library::order::move_in(&lib, &kind, &id, up)?;
            crate::library::order::list(&lib, &kind)
        }
    }
}

/// Saves one of an Addon's settings, then reads its catalog again with it.
#[tauri::command]
pub async fn addon_set_field(app: AppHandle, id: String, field: String, value: String) -> Result<View, String> {
    let addons = app.state::<Addons>();
    addons.set_field(&id, &field, &value)?;
    addons.publish();
    addons.refresh_one(&id).await;
    addons.views().into_iter().find(|v| v.id == id).ok_or_else(|| format!("No Addon {id}"))
}

/// Reads an Addon's catalog now with its settings and says whether it worked.
#[tauri::command]
pub async fn addon_check(app: AppHandle, id: String) -> Result<Check, String> {
    let addons = app.state::<Addons>();
    addons.refresh_one(&id).await;
    let v = addons.views().into_iter().find(|v| v.id == id).ok_or_else(|| format!("No Addon {id}"))?;
    if let Some(f) = v.fields.iter().find(|f| f.required && !f.set) {
        return Ok(Check { ok: false, message: format!("Fill in {} first", f.label) });
    }
    if v.capabilities.contains(&Capability::Wallpapers) {
        return Ok(match wallpapers::check(&id).await {
            Ok(()) => Check { ok: true, message: "Connected: wallpaper source is ready".into() },
            Err(message) => Check { ok: false, message },
        });
    }
    Ok(match (&v.problem, &v.report.error) {
        (Some(e), _) | (None, Some(e)) => Check { ok: false, message: e.clone() },
        _ => Check { ok: true, message: format!("Working: {} entries", v.report.entries) },
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub ok: bool,
    pub message: String,
}

/// Refreshes every enabled Addon's catalog now.
#[tauri::command]
pub async fn addons_refresh(app: AppHandle) -> Result<Vec<View>, String> {
    let addons = app.state::<Addons>();
    addons.refresh_due(true).await;
    Ok(all_views(&app))
}

/// What an Addon at an address or in a file is, before installing it.
#[derive(Serialize)]
pub struct Preview {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub capabilities: Vec<Capability>,
    pub hosts: Vec<String>,
    pub compatible: Result<(), String>,
    /// Replaces an installed Addon of that id.
    pub replaces: Option<String>,
}

async fn read_package(from: &str) -> Result<Package, String> {
    let path = Path::new(from);
    if !from.starts_with("https://") && (path.is_absolute() || path.exists()) {
        let p = path.to_path_buf();
        tauri::async_runtime::spawn_blocking(move || package::from_file(&p)).await.map_err(|e| e.to_string())?
    } else {
        package::from_url(from).await
    }
}

#[tauri::command]
pub async fn addon_preview(app: AppHandle, from: String) -> Result<Preview, String> {
    let pkg = read_package(&from).await?;
    let m = pkg.manifest;
    let replaces = app.state::<Addons>().views().into_iter().find(|v| v.id == m.id).map(|v| v.version);
    Ok(Preview {
        compatible: m.compatible(&app_version()),
        id: m.id,
        name: m.name,
        version: m.version,
        description: m.description,
        author: m.author,
        capabilities: m.capabilities,
        hosts: m.hosts,
        replaces,
    })
}

/// Installs an Addon from an address (its addon.json, or a repository) or a file here.
#[tauri::command]
pub async fn addon_install(app: AppHandle, from: String) -> Result<View, String> {
    let pkg = read_package(&from).await?;
    app.state::<Addons>().install(pkg).await
}

#[tauri::command]
pub fn addon_removal_impact(addons: State<'_, Addons>, id: String) -> Vec<String> {
    addons.removal_impact(&id)
}

#[tauri::command]
pub fn addon_remove(app: AppHandle, id: String) -> Result<Vec<View>, String> {
    app.state::<Addons>().remove(&id)?;
    Ok(all_views(&app))
}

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
fn listing(from: &str, text: &str) -> Listing {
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

/// Which Addon a project installs from.
#[tauri::command]
pub fn set_source_choice(app: AppHandle, id: String, addon: String) -> Result<(), String> {
    let lib = app.state::<crate::library::Library>();
    lib.update_config(|c| {
        c.settings.source_choices.insert(id, addon);
    })?;
    app.state::<Addons>().publish();
    Ok(())
}

#[cfg(test)]
mod tests;

/// Lazy wallpaper lookups, in the player's source order. Credentials stay in the backend.
#[tauri::command]
pub fn addon_wallpapers(query: wallpapers::Query) -> Vec<String> { wallpapers::urls(&query) }
