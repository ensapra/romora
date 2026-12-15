//! Syncing emulators' and ports' portable settings between the player's devices. Each Addon
//! entry declares which settings travel (`setup.sync`); `autosetup::sync` reads and writes
//! them. The UI merges them with the copy in the player's settings gist (newest change wins).
//!
//! A value's name is `<project id>|<file name>|<section>|<key>`, so the same file on another
//! platform (another folder) is the same setting.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::autosetup::{self, sync::SEP};
use crate::catalog::{self, ConfigFormat, Manifest, SyncFile};
use crate::launcher::Launcher;
use crate::library::Library;
use crate::storage::Place;

/// One installed program's synced file on this device.
struct Target {
    prefix: String,
    format: ConfigFormat,
    path: PathBuf,
    file: SyncFile,
    owned: Vec<String>,
}

/// Every synced config file of every installed program that is on this device now.
fn targets(app: &AppHandle) -> Vec<Target> {
    let platform = catalog::current_platform();
    let Ok(installed) = crate::apps::installed_apps(app.clone()) else { return Vec::new() };
    let emulators = app.state::<Library>().folder(Place::Emulators);
    let mut out = Vec::new();
    for i in installed {
        let Some(m) = catalog::find(&i.id) else { continue };
        let Some(setup) = m.setup.as_ref().filter(|s| !s.sync.is_empty()) else { continue };
        let values = folder_values(app, &m, &i, &emulators);
        for file in &setup.sync {
            let Some((format, template)) = file.file_for(setup, platform) else { continue };
            let Some((values, program, install)) = &values else { continue };
            let path = match autosetup::config_path(template, values, program, install) {
                Ok(Some(p)) => p,
                Ok(None) => continue,
                Err(e) => {
                    log::warn!("Config sync skips {}: {e}", m.name);
                    continue;
                }
            };
            // Only files the program made itself: a new file with a few keys could look
            // like an old config to it.
            if !path.is_file() {
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            out.push(Target {
                prefix: format!("{}{SEP}{name}{SEP}", m.id),
                format,
                path,
                file: file.clone(),
                owned: autosetup::sync::owned(setup),
            });
        }
    }
    out
}

/// The placeholders for an installed program's config paths, with its program and install
/// folder. On Android only Romora's shared folder (`{shared}`) is reachable.
fn folder_values(app: &AppHandle, m: &Manifest, i: &crate::apps::Installed, emulators: &Path) -> Option<(autosetup::Values, PathBuf, PathBuf)> {
    if cfg!(target_os = "android") {
        let package = Some(i.package.clone()).filter(|p| !p.is_empty()).or_else(|| m.build_for("android")?.android.as_ref().map(|a| a.package.clone()))?;
        let shared = crate::platform::applications::shared_root_for(app, &package)?;
        let mut v = autosetup::Values::default();
        v.set("shared", &shared);
        return Some((v, shared.clone(), shared));
    }
    let (program, install) = crate::launcher::installed_program(m, i)?;
    Some((autosetup::folder_values(&m.id, &program, &install, emulators), program, install))
}

fn read_text(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// The synced settings of every installed program, by name.
#[tauri::command(async)]
pub fn config_sync_read(app: AppHandle) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for t in targets(&app) {
        let Some(text) = read_text(&t.path) else { continue };
        match autosetup::sync::read(t.format, &text, &t.file.keys, &t.owned) {
            Ok(values) => out.extend(values.into_iter().map(|(k, v)| (format!("{}{k}", t.prefix), v))),
            Err(e) => log::warn!("Config sync could not read {}: {e}", t.path.display()),
        }
    }
    out
}

/// Writes synced settings into the installed programs' config files. Returns the names now
/// holding the given value, so the UI knows which ones took. Nothing is written while a game
/// runs: the program would overwrite it when it closes.
#[tauri::command(async)]
pub fn config_sync_write(app: AppHandle, values: BTreeMap<String, Value>) -> Vec<String> {
    if app.state::<Launcher>().is_playing() {
        return Vec::new();
    }
    let mut done = Vec::new();
    for t in targets(&app) {
        let mine: BTreeMap<String, Value> =
            values.iter().filter_map(|(k, v)| Some((k.strip_prefix(&t.prefix)?.to_string(), v.clone()))).collect();
        if mine.is_empty() {
            continue;
        }
        let Some(text) = read_text(&t.path) else { continue };
        let next = match autosetup::sync::write(t.format, &text, &mine, &t.file.keys, &t.owned) {
            Ok(next) => next,
            Err(e) => {
                log::warn!("Config sync could not update {}: {e}", t.path.display());
                continue;
            }
        };
        if next != text {
            let tmp = t.path.with_extension("romora-tmp");
            if let Err(e) = std::fs::write(&tmp, &next).and_then(|_| std::fs::rename(&tmp, &t.path)) {
                log::warn!("Config sync could not write {}: {e}", t.path.display());
                continue;
            }
        }
        // What the file holds now: only those really there count as taken.
        let now = autosetup::sync::read(t.format, &next, &t.file.keys, &t.owned).unwrap_or_default();
        done.extend(mine.into_iter().filter(|(k, v)| now.get(k) == Some(v)).map(|(k, _)| format!("{}{k}", t.prefix)));
    }
    done
}
