//! Pictures Addons give: box art and title screens for games (`covers`) and icons for apps
//! whose listing has none (`icons`). Each such Addon has a script that answers "where to look"
//! with addresses on its own hosts; Romora tries them in the player's Addon order and keeps
//! nothing but what it shows. The app knows no picture source by name.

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
    hosts: Vec<String>,
    ast: rhai::AST,
    data: Value,
}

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
        Some(Arc::new(Self { id: m.id.clone(), name: m.name.clone(), hosts: m.hosts.clone(), ast, data }))
    }

    /// Runs `function(arg, data)` and keeps the https addresses on the Addon's hosts.
    fn urls(&self, function: &str, arg: Value) -> Vec<String> {
        let out = match super::script::call_compiled(&self.ast, function, vec![arg, self.data.clone()]) {
            Ok(v) => v,
            Err(e) => {
                log::warn!("{}: {e}", self.id);
                return Vec::new();
            }
        };
        let allowed = |u: &str| {
            super::manifest::https(u).is_ok_and(|url| url.host_str().is_some_and(|h| self.hosts.iter().any(|x| x.eq_ignore_ascii_case(h))))
        };
        out.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|u| allowed(u)).map(str::to_string).collect()
    }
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

/// Whether an enabled Addon looks covers up online.
pub fn covers_on() -> bool {
    !covers_addons().is_empty()
}

/// The covers Addons in use, by id and name, in order.
pub fn covers_names() -> Vec<(String, String)> {
    covers_addons().iter().map(|p| (p.id.clone(), p.name.clone())).collect()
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
    let arg = serde_json::to_value(&q).unwrap_or(Value::Null);
    let mut out: Vec<(String, String)> = Vec::new();
    for p in covers_addons() {
        for u in p.urls("covers", arg.clone()) {
            if !out.iter().any(|(_, x)| *x == u) {
                out.push((p.id.clone(), u));
            }
        }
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
    let probe = CoverQuery { console: console.clone(), names: vec!["x".into()], title: None, kind: CoverKind::Boxart };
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
}
