//! Reading an Addon's catalog: its answers fetched, run through its script, checked, and the
//! last good result kept.

use std::collections::BTreeMap;
use std::path::Path;

use super::manifest::Manifest;
use super::package::Package;
use serde_json::{Value, json};
use tauri::{Emitter, Manager};

use crate::catalog::Manifest as Entry;
use crate::locks::{MutexExt, RwLockExt};

use super::fields::{context, fields_of, with_fields};
use super::prefs::Prefs;
use super::view::Report;
use super::{MAX_PROBLEMS, entries, fetch, manifest, now, script};

/// Known BIOS and firmware dumps by console (RomM slug).
pub type Firmware = BTreeMap<String, Vec<crate::catalog::KnownFile>>;

/// Whether a default Addon starts switched on when Romora first installs it: as the setting it
/// took over was (`legacy_switch`), else unless it `starts_off`.
pub(super) fn starts_on(m: &Manifest, settings: &Value) -> bool {
    m.legacy_switch.as_ref().and_then(|k| settings.get(k)).and_then(Value::as_bool).unwrap_or(!m.starts_off)
}

/// `report` with its last refresh forgotten when `upgraded`, so the new version's catalog is
/// read at the next refresh instead of the old version's entries staying until it is due.
pub(super) fn stale_if(mut report: Report, upgraded: bool) -> Report {
    if upgraded {
        report.refreshed_at = None;
    }
    report
}

/// Removes an Addon another one replaced: its folder, cache and every choice naming it.
pub(super) fn retire(root: &Path, cache: &Path, prefs: &mut Prefs, id: &str) {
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

pub(super) fn cached_entries(cache: &Path, addon: &str) -> Vec<Entry> {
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
pub(super) async fn run_catalog(pkg: &Package, cache: &Path) -> Result<(Vec<Entry>, Firmware, Report), String> {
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
