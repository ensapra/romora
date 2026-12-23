//! An Addon's settings (addresses, sign-ins): their values, filled into its requests.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::RwLock;

use super::manifest::Manifest;
use serde_json::{Value, json};
use tauri::{Emitter, Manager};

use crate::catalog::Manifest as Entry;
use crate::locks::{MutexExt, RwLockExt};

use super::{Addons, app_version, manifest};

pub(super) fn fill(template: &str, m: &Entry) -> String {
    let enc = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.~".contains(c) { c.to_string() } else { format!("%{:02X}", c as u32 & 0xff) }).collect::<String>();
    template.replace("{source_id}", &enc(&m.source_id)).replace("{repo}", &m.source.repo)
}

/// Where installed Addons' files live, for scripts read at release time.
pub(super) static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);

pub(super) fn script_text(addon: &str, file: &str) -> Result<String, String> {
    let root = ROOT.read_locked().clone().ok_or("Addons are not loaded")?;
    std::fs::read_to_string(root.join(addon).join(file)).map_err(|e| format!("{addon}/{file}: {e}"))
}

/// Each Addon's settings as its scripts and requests get them, kept current by `publish`.
pub(super) static FIELD_VALUES: RwLock<Option<HashMap<String, serde_json::Map<String, Value>>>> = RwLock::new(None);

pub(super) fn fields_of(addon: &str) -> serde_json::Map<String, Value> {
    FIELD_VALUES.read_locked().as_ref().and_then(|f| f.get(addon).cloned()).unwrap_or_default()
}

pub(super) fn context(addon: &Manifest) -> Value {
    json!({ "app_version": env!("CARGO_PKG_VERSION"), "addon_version": addon.version, "api": manifest::API, "fields": fields_of(&addon.id) })
}

/// A request address with the Addon's settings filled in (`{field:<id>}`, URL-encoded).
pub(super) fn with_fields(url: &str, fields: &serde_json::Map<String, Value>) -> String {
    let mut out = url.to_string();
    for (id, v) in fields {
        let v = v.as_str().unwrap_or_default();
        let enc: String = v.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        out = out.replace(&format!("{{field:{id}}}"), &enc);
    }
    out
}

pub(super) fn secret_key(addon: &str, field: &str) -> String {
    format!("addon:{addon}:{field}")
}
