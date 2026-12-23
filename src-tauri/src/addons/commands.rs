//! The Addons page's commands.

use std::collections::HashMap;
use std::path::Path;

use super::manifest::Capability;
use super::package::Package;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::locks::{MutexExt, RwLockExt};

use super::view::{View, all_views};
use super::{Addons, app_version, entries, manifest, package, pictures, wallpapers};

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
pub fn addon_remove(app: AppHandle, id: String) -> Result<Vec<View>, String> {
    app.state::<Addons>().remove(&id)?;
    Ok(all_views(&app))
}

/// Lazy wallpaper lookups, in the player's source order. Credentials stay in the backend.
#[tauri::command]
pub fn addon_wallpapers(query: wallpapers::Query) -> Vec<String> { wallpapers::urls(&query) }
