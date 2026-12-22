//! `addon.json`: what an Addon is, what it can do and what it needs. Version 1 of the Addon
//! interface (`api = 1`). See `docs/addons.md` and `addons/schema/v1/`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The Addon interface version this app implements. An Addon asking for another is not loaded.
pub const API: u32 = 1;
/// The file every Addon folder has at its top.
pub const FILE: &str = "addon.json";
/// The most an Addon folder may hold, so a broken one can't fill the disk.
pub const MAX_ADDON_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Capability {
    /// Lists ports and emulators (`catalog`).
    Catalog,
    /// Lists an entry's releases itself (`releases`), instead of Romora reading its forge.
    Releases,
    /// Brings integration instructions (setup, BIOS, saves, launch details, firmware lists) for
    /// entries. Without `catalog` as well, its entries only add to projects other Addons list:
    /// they never show up on their own.
    Profiles,
    /// Says where to find box art and title screens for a game (`covers`).
    Covers,
    /// Says where to find an app's icon when its listing gives none (`icons`).
    Icons,
    /// Landscape artwork for Home, through an authenticated provider adapter.
    Wallpapers,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// Addon interface version it was written for.
    pub api: u32,
    pub id: String,
    pub name: String,
    /// Semantic version of the Addon itself.
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    /// Apps this Addon works with, e.g. `{ "romora": ">=0.2.0" }`.
    #[serde(default)]
    pub requires: BTreeMap<String, String>,
    pub capabilities: Vec<Capability>,
    /// Hosts its requests may reach. Anything else is refused, redirects included.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// Where the newest `addon.json` of this Addon is published.
    #[serde(default)]
    pub update: Option<String>,
    /// SHA-256 of each other file of the Addon, by path inside its folder. Only these files
    /// are fetched, and each must match.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub catalog: Option<CatalogSpec>,
    #[serde(default)]
    pub releases: Option<ReleasesSpec>,
    /// Settings the player fills in for this Addon (an address, an account, a key). Scripts
    /// read them as `context.fields`, request addresses as `{field:<id>}`. Secret ones are
    /// kept in the system keychain.
    #[serde(default)]
    pub fields: Vec<FieldSpec>,
    #[serde(default)]
    pub covers: Option<PicturesSpec>,
    #[serde(default)]
    pub icons: Option<PicturesSpec>,
    #[serde(default)]
    pub wallpapers: Option<WallpapersSpec>,
    /// Starts switched off when Romora installs it by itself (a default Addon on first run).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starts_off: bool,
    /// A default Addon that used to start switched off and now starts on: Romora switches it on
    /// once for players who still have it off. Switching it off again afterwards sticks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub switch_on_once: bool,
    /// Older Addons this one takes the place of: installing it removes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<String>,
    /// A switch in Romora's settings that turned this feature on or off before it became an
    /// Addon: its value becomes the Addon's on/off state the first time it is installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_switch: Option<String>,
}

/// Where pictures are: a script whose function (`covers(game, data)` or `icons(app, data)`)
/// returns addresses to try, best first, all on the Addon's `hosts`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PicturesSpec {
    pub script: String,
    /// A JSON file of the Addon handed to the script as `data` (a lookup table, say).
    #[serde(default)]
    pub data: Option<String>,
}

/// Authenticated landscape-art providers supported by this app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperProvider { Steamgriddb, Igdb, Screenscraper }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WallpapersSpec { pub provider: WallpaperProvider }

/// One setting an Addon asks the player for.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldSpec {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub kind: FieldKind,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    #[default]
    Text,
    Url,
    Secret,
}

/// How the Addon's catalog is fetched and read.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogSpec {
    /// Hours between automatic refreshes (1 to 168). Default 12.
    #[serde(default = "default_refresh")]
    pub refresh_hours: u32,
    /// What to fetch. Each response is handed to the script under its `id`.
    #[serde(default)]
    pub requests: Vec<Request>,
    /// Entries shipped in the Addon itself (a file in `files`).
    #[serde(default)]
    pub data: Option<String>,
    /// Script whose `catalog(responses, context)` returns the entries. Without one, the
    /// responses (or `data`) must already be an array of entries.
    #[serde(default)]
    pub script: Option<String>,
}

fn default_refresh() -> u32 {
    12
}

/// One request of a catalog.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub id: String,
    /// Tried in order: later ones are mirrors, used when the ones before can't be reached.
    pub urls: Vec<String>,
    #[serde(default)]
    pub format: Format,
    /// Pages to follow, for APIs that answer a page at a time.
    #[serde(default)]
    pub pages: Option<Pages>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    Json,
    /// A zip of JSON files: the script gets `{ "<path>": <json>, … }`.
    Zip,
    /// XML, as nested `{ tag, attrs, text, children }` maps.
    Xml,
    /// Plain text, as one string.
    Text,
}

/// Cursor paging: the answer's `next` field names the next page, passed back as `param`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pages {
    /// Query parameter that takes the cursor.
    pub param: String,
    /// Field of the answer holding the next cursor (null or missing at the end).
    pub next: String,
    /// Field of the answer holding the page's items. The script gets them all as one array.
    pub items: String,
    /// At most this many pages (default 100).
    #[serde(default = "default_max_pages")]
    pub max: u32,
}

fn default_max_pages() -> u32 {
    100
}

/// How an entry's releases are listed, for Addons whose source verifies releases itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleasesSpec {
    /// `{source_id}` is the entry's id in the Addon, `{repo}` its repository.
    pub urls: Vec<String>,
    /// Script whose `releases(response, entry, context)` returns the releases.
    pub script: String,
    /// Where the release's own setup profile (`recomplauncher.json`) can be read, if the
    /// source keeps a copy. Same placeholders.
    #[serde(default)]
    pub profile: Option<String>,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let m: Manifest = serde_json::from_str(text).map_err(|e| format!("addon.json: {e}"))?;
        m.validate()?;
        Ok(m)
    }

    pub fn version(&self) -> semver::Version {
        semver::Version::parse(&self.version).unwrap_or(semver::Version::new(0, 0, 0))
    }

    pub fn has(&self, c: Capability) -> bool {
        self.capabilities.contains(&c)
    }

    /// Whether its entries show up on their own; profiles-only Addons only add to others'.
    pub fn lists(&self) -> bool {
        self.has(Capability::Catalog)
    }

    fn validate(&self) -> Result<(), String> {
        if self.api != API {
            return Err(format!("{} is written for Addon interface {}, this Romora reads {API}", self.id, self.api));
        }
        if !id_ok(&self.id) {
            return Err(format!("invalid Addon id `{}`: 2 to 40 lowercase letters, digits and `-`", self.id));
        }
        if self.name.trim().is_empty() {
            return Err(format!("{}: name is empty", self.id));
        }
        semver::Version::parse(&self.version).map_err(|e| format!("{}: version `{}`: {e}", self.id, self.version))?;
        for (app, req) in &self.requires {
            semver::VersionReq::parse(req).map_err(|e| format!("{}: requires.{app} `{req}`: {e}", self.id))?;
        }
        if self.capabilities.is_empty() {
            return Err(format!("{}: lists no capabilities", self.id));
        }
        for (i, f) in self.fields.iter().enumerate() {
            if !id_ok(&f.id) || f.label.trim().is_empty() || self.fields[..i].iter().any(|o| o.id == f.id) {
                return Err(format!("{}: field `{}` needs a unique id (lowercase letters, digits, `-`) and a label", self.id, f.id));
            }
        }
        for host in &self.hosts {
            if !host_ok(host) {
                return Err(format!("{}: `{host}` is not a host name", self.id));
            }
        }
        if let Some(u) = &self.update {
            https(u).map_err(|e| format!("{}: update {e}", self.id))?;
        }
        for (path, sha) in &self.files {
            if !file_path_ok(path) {
                return Err(format!("{}: file `{path}` must be a plain path inside the Addon", self.id));
            }
            if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("{}: files.{path} must be a SHA-256 (64 hex digits)", self.id));
            }
        }
        let named = |f: &Option<String>, what: &str| match f {
            Some(f) if !self.files.contains_key(f) => Err(format!("{}: {what} `{f}` is not listed in files", self.id)),
            _ => Ok(()),
        };
        match (&self.catalog, self.has(Capability::Catalog) || self.has(Capability::Profiles)) {
            (Some(c), true) => {
                if !(1..=168).contains(&c.refresh_hours) {
                    return Err(format!("{}: catalog.refresh_hours must be 1 to 168", self.id));
                }
                if c.requests.is_empty() && c.data.is_none() {
                    return Err(format!("{}: catalog needs requests or data", self.id));
                }
                named(&c.data, "catalog.data")?;
                named(&c.script, "catalog.script")?;
                for r in &c.requests {
                    if r.urls.is_empty() {
                        return Err(format!("{}: request {} has no urls", self.id, r.id));
                    }
                    for u in &r.urls {
                        self.allowed(u).map_err(|e| format!("{}: request {}: {e}", self.id, r.id))?;
                    }
                }
            }
            (None, true) => return Err(format!("{}: the catalog and profiles capabilities need a catalog section", self.id)),
            (Some(_), false) => return Err(format!("{}: a catalog section needs the catalog or profiles capability", self.id)),
            (None, false) => {}
        }
        match (&self.releases, self.has(Capability::Releases)) {
            (Some(r), true) => {
                named(&Some(r.script.clone()), "releases.script")?;
                for u in r.urls.iter().chain(&r.profile) {
                    self.allowed(&u.replace("{source_id}", "x").replace("{repo}", "o/r"))
                        .map_err(|e| format!("{}: releases: {e}", self.id))?;
                }
            }
            (None, true) => return Err(format!("{}: the releases capability needs a releases section", self.id)),
            (Some(_), false) => return Err(format!("{}: a releases section needs the releases capability", self.id)),
            (None, false) => {}
        }
        for (spec, cap, what) in [(&self.covers, Capability::Covers, "covers"), (&self.icons, Capability::Icons, "icons")] {
            match (spec, self.has(cap)) {
                (Some(p), true) => {
                    named(&Some(p.script.clone()), &format!("{what}.script"))?;
                    named(&p.data, &format!("{what}.data"))?;
                }
                (None, true) => return Err(format!("{}: the {what} capability needs a {what} section", self.id)),
                (Some(_), false) => return Err(format!("{}: a {what} section needs the {what} capability", self.id)),
                (None, false) => {}
            }
        }
        if self.has(Capability::Wallpapers) != self.wallpapers.is_some() {
            return Err(format!("{}: wallpapers capability and section must appear together", self.id));
        }
        if let Some(r) = self.replaces.iter().find(|r| !id_ok(r) || **r == self.id) {
            return Err(format!("{}: replaces `{r}`, which is not another Addon id", self.id));
        }
        Ok(())
    }

    /// Whether this Addon may fetch `url`: https, on one of its hosts.
    pub fn allowed(&self, url: &str) -> Result<reqwest::Url, String> {
        let u = https(url)?;
        let host = u.host_str().unwrap_or_default();
        if self.hosts.iter().any(|h| h.eq_ignore_ascii_case(host)) {
            Ok(u)
        } else {
            Err(format!("{host} is not one of the Addon's hosts"))
        }
    }

    /// Whether this app version meets `requires.romora`.
    pub fn compatible(&self, app: &semver::Version) -> Result<(), String> {
        match self.requires.get("romora") {
            Some(req) => {
                let req = semver::VersionReq::parse(req).map_err(|e| e.to_string())?;
                // Pre-release apps (0.2.0-dev) count as their release for this check.
                let plain = semver::Version::new(app.major, app.minor, app.patch);
                if req.matches(&plain) {
                    Ok(())
                } else {
                    Err(format!("needs Romora {req}, this is {app}"))
                }
            }
            None => Ok(()),
        }
    }
}

pub fn id_ok(id: &str) -> bool {
    (2..=40).contains(&id.len())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
}

fn host_ok(host: &str) -> bool {
    host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

pub fn https(url: &str) -> Result<reqwest::Url, String> {
    let u = reqwest::Url::parse(url).map_err(|e| format!("`{url}`: {e}"))?;
    if u.scheme() != "https" || u.host_str().is_none() || !u.username().is_empty() || u.password().is_some() {
        return Err(format!("`{url}` must be a plain https address"));
    }
    Ok(u)
}

/// A relative path inside the Addon's folder: no `..`, no absolute paths, no hidden files.
pub fn file_path_ok(path: &str) -> bool {
    !path.is_empty()
        && path != FILE
        && path.split('/').all(|s| !s.is_empty() && !s.starts_with('.'))
        && path.chars().all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> serde_json::Value {
        serde_json::json!({
            "api": 1, "id": "demo", "name": "Demo", "version": "1.0.0",
            "capabilities": ["catalog"], "hosts": ["example.org"],
            "files": { "catalog.rhai": "0".repeat(64) },
            "catalog": { "requests": [{ "id": "list", "urls": ["https://example.org/list.json"] }], "script": "catalog.rhai" }
        })
    }

    fn parse(v: serde_json::Value) -> Result<Manifest, String> {
        Manifest::parse(&v.to_string())
    }

    #[test]
    fn reads_a_valid_addon() {
        let m = parse(base()).unwrap();
        assert_eq!(m.catalog.unwrap().refresh_hours, 12);
    }

    #[test]
    fn refuses_other_interfaces_hosts_and_paths() {
        let mut v = base();
        v["api"] = 2.into();
        assert!(parse(v).unwrap_err().contains("interface 2"));
        let mut v = base();
        v["catalog"]["requests"][0]["urls"][0] = "https://evil.example/x".into();
        assert!(parse(v).unwrap_err().contains("not one of the Addon's hosts"));
        let mut v = base();
        v["catalog"]["requests"][0]["urls"][0] = "http://example.org/x".into();
        assert!(parse(v).is_err());
        let mut v = base();
        v["files"] = serde_json::json!({ "../x.rhai": "0".repeat(64) });
        assert!(parse(v).is_err());
        let mut v = base();
        v["catalog"]["script"] = "missing.rhai".into();
        assert!(parse(v).unwrap_err().contains("not listed"));
        let mut v = base();
        v["surprise"] = true.into();
        assert!(parse(v).is_err(), "unknown fields are refused");
    }

    #[test]
    fn checks_the_app_version() {
        let mut v = base();
        v["requires"] = serde_json::json!({ "romora": ">=0.3.0" });
        let m = parse(v).unwrap();
        assert!(m.compatible(&semver::Version::parse("0.2.5").unwrap()).is_err());
        assert!(m.compatible(&semver::Version::parse("0.3.0-dev").unwrap()).is_ok());
    }
}
