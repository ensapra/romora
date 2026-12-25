//! Pictures Addons give: box art and title screens for games (`covers`) and icons for apps
//! whose listing has none (`icons`). Each such Addon has a script that answers "where to look"
//! with addresses on its own hosts; Romora tries them in the player's Addon order and keeps
//! nothing but what it shows. The app knows no picture source by name.
//!
//! A covers Addon whose source must be searched first (a wiki, a game database) answers
//! `#{ search: "https://…" }` instead of a picture address. Romora turns that into a lookup
//! address (the search address, marked with the Addon and the game) and only searches when a
//! view gets that far down the list: it fetches the answer, hands it to the Addon's
//! `pick(answer, game, data)` and shows the first picture that comes back.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use serde::Serialize;
use serde_json::{json, Value};

use super::manifest::Capability;
use super::package::Package;
use crate::locks::{MutexExt, RwLockExt};

/// One enabled picture Addon, its script compiled once.
pub struct Pictures {
    pub id: String,
    pub name: String,
    manifest: super::manifest::Manifest,
    ast: rhai::AST,
    data: Value,
}

/// Marks a search address as a lookup: `<search>#romora-cover=<addon>&game=<json>`. Servers never
/// see the part after `#`.
const LOOKUP: &str = "romora-cover=";
/// Searches at once, across all covers Addons: they are services shared by every player.
static SEARCHES: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
/// What a search may send back.
const MAX_ANSWER: usize = 4 * 1024 * 1024;

impl Pictures {
    /// The Addon's `covers` or `icons` part, ready to run; None when it has none or it's broken.
    pub fn load(pkg: &Package, cap: Capability) -> Option<Arc<Self>> {
        let m = &pkg.manifest;
        let spec = match cap {
            Capability::Covers => m.covers.as_ref(),
            Capability::Icons => m.icons.as_ref(),
            _ => None,
        }
        .filter(|_| m.has(cap))?;
        let text = |f: &str| pkg.files.get(f).map(|b| String::from_utf8_lossy(b).into_owned());
        let ast = super::script::compile(&text(&spec.script)?).map_err(|e| log::error!("{}: {e}", m.id)).ok()?;
        let data = spec.data.as_deref().and_then(text).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        Some(Arc::new(Self { id: m.id.clone(), name: m.name.clone(), manifest: m.clone(), ast, data }))
    }

    /// Runs `function(arg, data)` and keeps the https addresses on the Addon's hosts. A
    /// `#{ search }` answer becomes a lookup address for `arg` (see the module docs).
    fn urls(&self, function: &str, arg: Value) -> Vec<String> {
        self.run_script(function, vec![arg.clone(), self.data.clone()], Some(&arg))
    }

    fn run_script(&self, function: &str, args: Vec<Value>, game: Option<&Value>) -> Vec<String> {
        let out = match super::script::call_compiled(&self.ast, function, args) {
            Ok(v) => v,
            Err(e) => {
                log::warn!("{}: {e}", self.id);
                return Vec::new();
            }
        };
        let allowed = |u: &str| self.manifest.allowed(u).is_ok();
        let item = |v: &Value| match (v, game) {
            (Value::String(u), _) => Some(u.clone()),
            (Value::Object(o), Some(game)) => o.get("search").and_then(Value::as_str).filter(|u| !u.contains('#')).map(|u| lookup_url(&self.id, u, game)),
            _ => None,
        };
        out.as_array().into_iter().flatten().filter_map(item).filter(|u| allowed(u)).collect()
    }

    /// Searches the Addon's source and returns the pictures its `pick` chooses, best first.
    async fn search(self: Arc<Self>, url: &str, game: Value) -> Result<Vec<String>, String> {
        let _turn = SEARCHES.acquire().await.map_err(|e| e.to_string())?;
        let u = self.manifest.allowed(url)?;
        let res = super::fetch::client(&self.manifest).get(u).timeout(std::time::Duration::from_secs(20)).send().await.map_err(|e| e.to_string())?;
        if matches!(res.status(), reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::GONE) {
            return Ok(Vec::new());
        }
        let mut res = res.error_for_status().map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|e| e.to_string())? {
            if bytes.len() + chunk.len() > MAX_ANSWER {
                return Err(format!("{}: the search answer is too large", self.id));
            }
            bytes.extend_from_slice(&chunk);
        }
        let answer: Value = serde_json::from_slice(&bytes).map_err(|e| format!("{}: not JSON: {e}", self.id))?;
        let data = self.data.clone();
        tokio::task::spawn_blocking(move || self.run_script("pick", vec![answer, game, data], None)).await.map_err(|e| e.to_string())
    }
}

/// `search` marked as a lookup by Addon `id` for `game`.
fn lookup_url(id: &str, search: &str, game: &Value) -> String {
    let game = serde_json::to_string(game).unwrap_or_default();
    let enc = super::script::url_encode;
    format!("{search}#{LOOKUP}{}&game={}", enc(id), enc(&game))
}

/// The Addon, search address and game a lookup address carries.
fn parse_lookup(url: &str) -> Option<(String, String, Value)> {
    let (search, mark) = url.split_once('#')?;
    let pairs = reqwest::Url::parse(&format!("lookup:?{mark}")).ok()?;
    let get = |k: &str| pairs.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
    let id = get(LOOKUP.trim_end_matches('='))?;
    let game = serde_json::from_str(&get("game")?).ok()?;
    Some((id, search.to_string(), game))
}

/// For a lookup address: the pictures its Addon finds, best first (`Err` when the search
/// couldn't be made, so a miss isn't remembered while offline). `None` for any other address.
pub async fn found(url: &str) -> Option<Result<Vec<String>, String>> {
    if let Some(found) = super::wallpapers::found(url).await { return Some(found); }
    let (id, search, game) = parse_lookup(url)?;
    let Some(addon) = covers_addons().into_iter().find(|p| p.id == id) else {
        return Some(Ok(Vec::new()));
    };
    Some(addon.search(&search, game).await)
}

#[derive(Default)]
struct Enabled {
    covers: Vec<Arc<Pictures>>,
    icons: Vec<Arc<Pictures>>,
}

static ENABLED: RwLock<Option<Enabled>> = RwLock::new(None);
/// Whether any covers Addon knows a console, asked once per console.
static KNOWS: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

/// The enabled picture Addons, in the player's Addon order.
pub fn set(active: &[&Package]) {
    let load = |cap| active.iter().filter_map(|p| Pictures::load(p, cap)).collect();
    *ENABLED.write_locked() = Some(Enabled { covers: load(Capability::Covers), icons: load(Capability::Icons) });
    *KNOWS.locked() = None;
}

fn covers_addons() -> Vec<Arc<Pictures>> {
    ENABLED.read_locked().as_ref().map(|e| e.covers.clone()).unwrap_or_default()
}

/// Whether covers are looked up online, by a covers Addon or SteamGridDB.
pub fn covers_on() -> bool {
    !covers_addons().is_empty() || super::wallpapers::gives_covers()
}

/// The covers Addons in use, by id and name, in order.
pub fn covers_names() -> Vec<(String, String)> {
    covers_addons().iter().map(|p| (p.id.clone(), p.name.clone())).chain(super::wallpapers::covers_name()).collect()
}

/// What a picture is wanted for: the box (`boxart`), a wide title screen (`title`), or a
/// picture of the game being played (`snap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverKind {
    #[default]
    Boxart,
    Title,
    Snap,
}

/// A game to find pictures for: its console (Romora's slug), file names to try (as a dump
/// is named, best first) and, when only a title is known, the title.
#[derive(Debug, Clone, Default, Serialize, serde::Deserialize)]
pub struct CoverQuery {
    pub console: String,
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub kind: CoverKind,
}

/// Addresses to try for a game's picture, best first, each with the Addon giving it.
pub fn cover_urls(q: &CoverQuery) -> Vec<(String, String)> {
    let q = CoverQuery { console: console(&q.console), ..q.clone() };
    let mut arg = serde_json::to_value(&q).unwrap_or(Value::Null);
    // The console's full name, for sources searched by words ("Nintendo Switch 2").
    if let Some(o) = arg.as_object_mut() {
        o.insert("console_name".into(), json!(crate::platforms::display_name(&q.console)));
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for p in covers_addons() {
        for u in p.urls("covers", arg.clone()) {
            if !out.iter().any(|(_, x)| *x == u) {
                out.push((p.id.clone(), u));
            }
        }
    }
    // SteamGridDB needs the player's key, which scripts never see, so it is asked by the app. Its
    // art is made by players and not per console: it comes after the real boxes.
    if let (CoverKind::Boxart, Some(title)) = (q.kind, &q.title) {
        out.extend(super::wallpapers::cover_url(&q.console, title));
    }
    out
}

/// Romora's slug for a console however a source names it (`gc`, `Nintendo 64`).
fn console(name: &str) -> String {
    crate::platforms::canonical(name).unwrap_or(name).to_string()
}

/// Whether any covers Addon can look up games of `console` (so a cover is worth promising).
pub fn covers_known(console_name: &str) -> bool {
    let console = &console(console_name);
    if let Some(k) = KNOWS.locked().as_ref().and_then(|m| m.get(console).copied()) {
        return k;
    }
    let probe = CoverQuery { console: console.clone(), names: vec!["x".into()], title: Some("x".into()), kind: CoverKind::Boxart };
    let known = !cover_urls(&probe).is_empty();
    KNOWS.locked().get_or_insert_with(HashMap::new).insert(console.clone(), known);
    known
}

/// More places to look for an app's icon, best first, from the enabled icons Addons.
pub fn icon_urls(m: &crate::catalog::Manifest) -> Vec<String> {
    let icons = ENABLED.read_locked().as_ref().map(|e| e.icons.clone()).unwrap_or_default();
    if icons.is_empty() {
        return Vec::new();
    }
    let android = m.build_for("android").and_then(|b| b.android.as_ref()).map(|a| a.package.clone());
    let app = json!({
        "id": m.id,
        "name": m.name,
        "kind": m.kind,
        "repo": m.source.repo,
        "forge": m.source.forge.clone().unwrap_or_else(|| if m.source.gitlab { "gitlab.com".into() } else { "github.com".into() }),
        "android_package": android,
    });
    let mut out: Vec<String> = Vec::new();
    for p in icons {
        for u in p.urls("icons", app.clone()) {
            if !out.contains(&u) {
                out.push(u);
            }
        }
    }
    out
}

/// The Addons' own manifest check covers scripts; this only exists for tests.
#[cfg(test)]
pub fn load_for_test(pkg: &Package, cap: Capability) -> Arc<Pictures> {
    Pictures::load(pkg, cap).expect("picture Addon loads")
}

#[cfg(test)]
impl Pictures {
    pub fn run(&self, function: &str, arg: Value) -> Vec<String> {
        self.urls(function, arg)
    }

    /// `pick` on an answer, for a lookup address this Addon gave.
    pub fn pick(&self, lookup: &str, answer: Value) -> Vec<String> {
        let (id, _, game) = parse_lookup(lookup).expect("a lookup address");
        assert_eq!(id, self.id);
        self.run_script("pick", vec![answer, game, self.data.clone()], None)
    }

    /// Searches for a lookup address this Addon gave (live tests).
    pub async fn resolve(self: Arc<Self>, lookup: &str) -> Result<Vec<String>, String> {
        let (_, search, game) = parse_lookup(lookup).expect("a lookup address");
        self.search(&search, game).await
    }
}
