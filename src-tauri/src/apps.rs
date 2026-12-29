//! Installed recomps and emulators: listing and removing them. Each lives in the player's
//! emulators or recomps folder with a `romora.json` record: emulators in `<emulators>/<id>/`,
//! ports in `<recomps>/<console>/<id>/` (RomM platform slug, like the catalog). Older flat
//! `<recomps>/<id>/` installs are still found and updated in place.
//! Installing goes through the download queue (`downloads::install_app`).
//!
//! Versions: the install folder holds the version in use. Other versions the player keeps sit
//! in its hidden `.versions/<version>/` folder, holding only that release's own files, so
//! switching moves release files in and out and never touches what the program saved
//! (settings, portable data). On Android an emulator is an app of its own: one version.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::addons::releases::Channel;
use crate::library::Library;
use crate::platform::applications::{self, AndroidApp};
use crate::storage::Place;

/// The record written into each installed app's folder.
pub const INSTALLED_FILE: &str = "romora.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    pub version: String,
    pub file: String,
    /// Where it was unpacked (or the downloaded file itself, when it is not a zip).
    pub path: String,
    /// Android: the app id read from the downloaded APK itself. Romora looks for and starts
    /// this app, so a wrong `package` in the catalog cannot hide an installed emulator.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub package: String,
    /// The Addon it was installed from, and the entry's id there.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub addon: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_id: String,
    /// The release channel it follows: updates stay in it.
    #[serde(default)]
    pub channel: Channel,
    /// The release's own files, relative to the install folder. Moved out when another version
    /// is put in use; anything else in the folder is the program's own and stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// A copy the player installed themselves, outside Romora's folders: `path` is their folder,
    /// and only this record lives in Romora's. Nothing of theirs is ever moved, updated or removed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub linked: bool,
    /// Android: how the installed app names the release Romora last saw installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_device: Option<OnDevice>,
    /// Android: the release Romora last downloaded, which may never have been installed, while
    /// `version` is what Android reports. Filled in when listed, never saved.
    #[serde(skip)]
    pub downloaded: String,
    /// Android: the app's own icon as Android shows it (a PNG data URL). Read live, never saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// An Android app's version name is its developer's to choose and may say nothing about the
/// release it came from (or never change), so Romora notes which release it was given for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnDevice {
    pub release: String,
    /// The version name Android reported right after installing it.
    pub reported: String,
}

impl Installed {
    pub fn new(id: &str, version: &str) -> Self {
        Installed {
            id: id.into(),
            version: version.into(),
            file: String::new(),
            path: String::new(),
            package: String::new(),
            addon: String::new(),
            source_id: String::new(),
            channel: Channel::Stable,
            files: Vec::new(),
            linked: false,
            on_device: None,
            downloaded: String::new(),
            icon: None,
        }
    }
}

/// Hidden folder of an install that keeps its other versions.
pub const VERSIONS_DIR: &str = ".versions";

/// Versions kept besides the one in use, oldest dropped first after an update.
pub const KEEP_VERSIONS: usize = 3;

fn version_dir(dir: &Path, version: &str) -> PathBuf {
    dir.join(VERSIONS_DIR).join(crate::library::sanitize(version))
}

/// The versions kept in an install's `.versions` folder.
pub fn kept_versions(dir: &Path) -> Vec<Installed> {
    let Ok(entries) = std::fs::read_dir(dir.join(VERSIONS_DIR)) else { return Vec::new() };
    let mut out: Vec<(std::time::SystemTime, Installed)> = entries
        .flatten()
        .filter_map(|e| {
            let info = read_installed(&e.path())?;
            Some((e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), info))
        })
        .collect();
    out.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    out.into_iter().map(|(_, i)| i).collect()
}

/// Moves the release files of the version in use (`info`) into `.versions/<version>/`.
/// An install without a file list (or on Android) has nothing to keep.
pub fn stash(dir: &Path, info: &Installed) -> Result<(), String> {
    if info.files.is_empty() {
        return Ok(());
    }
    let to = version_dir(dir, &info.version);
    if to.exists() {
        std::fs::remove_dir_all(&to).map_err(|e| e.to_string())?;
    }
    move_files(dir, &to, &info.files)?;
    let mut kept = info.clone();
    kept.path = rebase(&info.path, dir, &to);
    std::fs::write(to.join(INSTALLED_FILE), serde_json::to_string_pretty(&kept).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(())
}

/// Puts a kept version back in use: the opposite of `stash`. Returns its record.
pub fn unstash(dir: &Path, version: &str) -> Result<Installed, String> {
    let from = version_dir(dir, version);
    let mut info = read_installed(&from).ok_or_else(|| format!("Version {version} is not kept here"))?;
    move_files(&from, dir, &info.files)?;
    info.path = rebase(&info.path, &from, dir);
    std::fs::remove_dir_all(&from).map_err(|e| e.to_string())?;
    Ok(info)
}

/// Puts back what `stash` moved out, all of it or as far as it got.
pub fn undo_stash(dir: &Path, info: &Installed) {
    let from = version_dir(dir, &info.version);
    if let Err(e) = move_files(&from, dir, &info.files) {
        log::error!("{}: version {} could not be put back: {e}", info.id, info.version);
        return;
    }
    let _ = std::fs::remove_dir_all(&from);
}

/// Drops kept versions past the newest `keep`.
pub fn prune(dir: &Path, keep: usize) {
    for old in kept_versions(dir).into_iter().skip(keep) {
        let _ = std::fs::remove_dir_all(version_dir(dir, &old.version));
    }
}

/// Removes one kept version.
pub fn drop_version(dir: &Path, version: &str) -> Result<(), String> {
    let path = version_dir(dir, version);
    if !path.join(INSTALLED_FILE).is_file() {
        return Err(format!("Version {version} is not kept here"));
    }
    std::fs::remove_dir_all(path).map_err(|e| e.to_string())
}

fn rebase(path: &str, from: &Path, to: &Path) -> String {
    Path::new(path).strip_prefix(from).map(|rel| to.join(rel).to_string_lossy().into_owned()).unwrap_or_else(|_| path.to_string())
}

fn move_files(from: &Path, to: &Path, files: &[String]) -> Result<(), String> {
    for rel in files {
        if rel.split(['/', '\\']).any(|p| p == ".." || p.is_empty()) {
            continue;
        }
        let (src, dst) = (from.join(rel), to.join(rel));
        if std::fs::symlink_metadata(&src).is_err() {
            continue;
        }
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if std::fs::symlink_metadata(&dst).is_ok_and(|m| m.is_dir()) {
            std::fs::remove_dir_all(&dst).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&src, &dst).map_err(|e| format!("Could not move {rel}: {e}"))?;
    }
    remove_empty_dirs(from);
    Ok(())
}

/// Folders a version's files left empty, bottom up; never `.versions` or the root itself.
fn remove_empty_dirs(dir: &Path) {
    fn visit(dir: &Path) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else { return false };
        let mut empty = true;
        for e in entries.flatten() {
            let path = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name() != VERSIONS_DIR && visit(&path) {
                let _ = std::fs::remove_dir(&path);
            } else {
                empty = false;
            }
        }
        empty
    }
    visit(dir);
}

/// Every file under `root`, relative and with `/`, for an install's file list.
pub fn list_files(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() && !t.is_symlink() => walk(root, &path, out),
                Ok(_) => {
                    if let Ok(rel) = path.strip_prefix(root) {
                        out.push(rel.to_string_lossy().replace('\\', "/"));
                    }
                }
                Err(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// Every folder that may hold installed apps, including the pre-0.2 location.
pub fn app_dirs(lib: &Library) -> Vec<PathBuf> {
    vec![lib.folder(Place::Emulators), lib.folder(Place::Recomps), lib.legacy_apps_dir()]
}

fn read_installed(dir: &Path) -> Option<Installed> {
    serde_json::from_str(&std::fs::read_to_string(dir.join(INSTALLED_FILE)).ok()?).ok()
}

/// Every Romora install under `dirs`, as `(folder, record)`: direct children and one console
/// folder deep. Never follows links, hidden folders or the inside of an install.
pub fn installed_in(dirs: &[PathBuf]) -> Vec<(PathBuf, Installed)> {
    fn visit(root: &Path, depth: usize, found: &mut Vec<(PathBuf, Installed)>) {
        let Ok(entries) = std::fs::read_dir(root) else { return };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.path());
        for entry in entries {
            // `file_type` does not follow symlinks, so a link to elsewhere is skipped.
            if !entry.file_type().is_ok_and(|t| t.is_dir()) || entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let dir = entry.path();
            if let Some(info) = read_installed(&dir) {
                found.push((dir, info));
            } else if depth > 0 && !dir.join(INSTALLED_FILE).exists() {
                visit(&dir, depth - 1, found);
            }
        }
    }
    let mut found = Vec::new();
    for dir in dirs {
        visit(dir, 1, &mut found);
    }
    found
}

pub async fn write_installed(dir: &Path, info: &Installed) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(info).map_err(std::io::Error::other)?;
    tokio::fs::write(dir.join(INSTALLED_FILE), json).await
}

/// Runs off the main thread: on Android it asks the system which apps are installed.
#[tauri::command(async)]
pub fn installed_apps(app: AppHandle) -> Result<Vec<Installed>, String> {
    installed(&app.state::<Library>())
}

pub fn installed(lib: &Library) -> Result<Vec<Installed>, String> {
    let recorded = installed_in(&app_dirs(lib))
        .into_iter()
        .map(|(_, info)| info)
        .fold(Vec::<Installed>::new(), |mut all, i| {
            if !all.iter().any(|a| a.id == i.id) {
                all.push(i);
            }
            all
        });
    if !cfg!(target_os = "android") {
        return Ok(recorded);
    }
    let catalog = android_packages();
    let mut packages: Vec<String> = catalog.iter().filter_map(|(_, p)| p.clone()).collect();
    packages.extend(recorded.iter().map(|r| r.package.clone()).filter(|p| !p.is_empty()));
    packages.sort();
    packages.dedup();
    Ok(on_android(recorded, &catalog, &applications::installed_packages(&packages)))
}

/// Android: the launcher icon of each downloaded APK whose app isn't installed (Romora shows
/// installed apps' icons from `installed_apps`), by catalog id. Read live from the file, never
/// saved. Empty off Android.
#[tauri::command(async)]
pub fn downloaded_app_icons(app: AppHandle) -> std::collections::BTreeMap<String, String> {
    if !cfg!(target_os = "android") {
        return Default::default();
    }
    let installed: Vec<String> = installed_apps(app.clone()).unwrap_or_default().into_iter().map(|i| i.id).collect();
    installed_in(&app_dirs(&app.state::<Library>()))
        .into_iter()
        .filter(|(_, i)| applications::is_apk(&i.file) && !installed.contains(&i.id))
        .filter_map(|(_, i)| Some((i.id.clone(), applications::apk_icon(&app, Path::new(&i.path))?)))
        .collect()
}

/// Each catalog entry with an Android build, as `(catalog id, package the catalog names)`.
fn android_packages() -> Vec<(String, Option<String>)> {
    crate::catalog::all()
        .iter()
        .filter_map(|m| {
            let package = m.build_for("android")?.android.as_ref().map(|a| a.package.clone());
            Some((m.id.clone(), package))
        })
        .collect()
}

/// On Android an emulator counts as installed when Android has its app, however it got there
/// (Romora's download or a store). A downloaded APK the player has not installed does not count.
/// The app id read from Romora's download comes first; the catalog's covers store installs.
fn on_android(recorded: Vec<Installed>, catalog: &[(String, Option<String>)], installed: &[AndroidApp]) -> Vec<Installed> {
    catalog
        .iter()
        .filter_map(|(id, package)| {
            let record = recorded.iter().find(|r| &r.id == id);
            let candidates = record.map(|r| r.package.as_str()).filter(|p| !p.is_empty()).into_iter().chain(package.as_deref());
            let app = candidates.into_iter().find_map(|p| installed.iter().find(|a| a.package == p))?;
            Some(match record {
                Some(r) => Installed {
                    version: match &r.on_device {
                        _ if !app.version.is_empty() => app.version.clone(),
                        Some(seen) if seen.reported.is_empty() => seen.release.clone(),
                        _ => r.version.clone(),
                    },
                    downloaded: r.version.clone(),
                    package: app.package.clone(),
                    icon: app.icon.clone(),
                    ..r.clone()
                },
                None => Installed { package: app.package.clone(), icon: app.icon.clone(), ..Installed::new(id, &app.version) },
            })
        })
        .collect()
}

/// The Android app id to start or remove for a catalog entry: the one Android reports as
/// installed (read from Romora's download, else the catalog's).
pub fn android_package(lib: &Library, id: &str) -> Option<String> {
    installed(lib).ok()?.into_iter().find(|i| i.id == id).map(|i| i.package).filter(|p| !p.is_empty())
}

/// How asking to uninstall a port or emulator went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Uninstalled {
    Gone,
    /// The player kept it, on Android's own screen.
    Kept,
    /// Still installed: saves in it can't be brought back first (`why`), and would be deleted with
    /// it. Only `anyway`, once the player was told, goes on.
    WouldLose { why: String },
}

/// `anyway`: the player accepted losing the saves an earlier call answered [`Uninstalled::WouldLose`] about.
#[tauri::command]
pub async fn uninstall_app(app: AppHandle, id: String, anyway: bool) -> Result<Uninstalled, String> {
    if !id_ok(&id) {
        return Err("invalid id".into());
    }
    if cfg!(target_os = "android") {
        // The player confirms on Android's own screen; keeping the app there changes nothing here.
        if let Some(package) = android_package(&app.state::<Library>(), &id) {
            // Everything it holds goes with it, so what the last sessions saved comes out first.
            let games = match crate::launcher::collect_before_uninstall(&app, &id, true, anyway).await {
                Ok(games) => games,
                Err(why) => return Ok(Uninstalled::WouldLose { why }),
            };
            let handle = app.clone();
            let gone = tauri::async_runtime::spawn_blocking(move || applications::open_uninstaller(&handle, &package))
                .await
                .map_err(|e| e.to_string())??;
            if !gone {
                return Ok(Uninstalled::Kept);
            }
            crate::launcher::after_uninstall(&app, games);
        }
    }
    let mut nothing_left = false;
    for (dir, info) in installed_in(&app_dirs(&app.state::<Library>())) {
        if info.id != id {
            continue;
        }
        let folder = dir.clone();
        let linked = info.linked;
        if linked {
            // The player's own copy stays where it is: only Romora's record goes.
            forget(&dir).await?;
        } else if info.files.is_empty() {
            tokio::fs::remove_dir_all(&dir).await.map_err(|e| e.to_string())?;
        } else {
            // Portable emulators and ports keep their saves and settings in their install:
            // only the release goes, and the folder too once nothing else is left in it.
            tauri::async_runtime::spawn_blocking(move || remove_release(&dir, &info)).await.map_err(|e| e.to_string())??;
        }
        nothing_left |= !linked && !folder.exists();
    }
    if nothing_left {
        crate::launcher::forget_uninstalled(&app, &id);
    }
    Ok(Uninstalled::Gone)
}

/// Removes an install's release files, its kept versions and its record, and leaves
/// everything the program made beside them (its saves and settings in portable mode).
/// The folder itself goes once nothing else is in it.
pub fn remove_release(dir: &Path, info: &Installed) -> Result<(), String> {
    for rel in &info.files {
        if rel.split(['/', '\\']).any(|p| p == ".." || p.is_empty()) {
            continue;
        }
        let path = dir.join(rel);
        match std::fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() => std::fs::remove_dir_all(&path),
            Ok(_) => std::fs::remove_file(&path),
            Err(_) => continue,
        }
        .map_err(|e| format!("Could not remove {rel}: {e}"))?;
    }
    let versions = dir.join(VERSIONS_DIR);
    if versions.exists() {
        std::fs::remove_dir_all(&versions).map_err(|e| e.to_string())?;
    }
    std::fs::remove_file(dir.join(INSTALLED_FILE)).map_err(|e| e.to_string())?;
    remove_empty_dirs(dir);
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

/// Removes a linked copy's record, and its folder once nothing else is in it.
async fn forget(dir: &Path) -> Result<(), String> {
    tokio::fs::remove_file(dir.join(INSTALLED_FILE)).await.map_err(|e| e.to_string())?;
    let _ = tokio::fs::remove_dir(dir).await;
    Ok(())
}

/// Uses a copy of `id` the player installed themselves in `folder`: Play starts it there and
/// its saves are found there. Nothing in their folder is moved, changed or deleted; Romora
/// keeps its record in its own folder, so Uninstall only forgets it. Desktop only.
#[tauri::command]
pub async fn link_app(app: AppHandle, id: String, folder: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = (app, id, folder);
        Err("On Android, Romora finds apps you installed yourself on its own".into())
    }
    #[cfg(not(target_os = "android"))]
    {
        if !id_ok(&id) {
            return Err("invalid id".into());
        }
        let m = crate::catalog::find(&id).ok_or_else(|| format!("{id} is not in any enabled Addon"))?;
        // Kept as the player picked it (no `\\?\` form on Windows), checked in its real form.
        let real = std::fs::canonicalize(&folder).map_err(|e| format!("Could not open {folder}: {e}"))?;
        let folder = std::path::absolute(&folder).map_err(|e| e.to_string())?;
        if !real.is_dir() {
            return Err("Choose the folder it is installed in".into());
        }
        if let Some((dir, info)) = install_of(&app, &id) {
            if !info.linked {
                return Err(format!("Romora already installed {}. Uninstall it first to use your own copy.", m.name));
            }
            forget(&dir).await?;
        }
        if app_dirs(&app.state::<Library>()).iter().any(|d| std::fs::canonicalize(d).is_ok_and(|d| real.starts_with(d))) {
            return Err("That folder is inside Romora's own folders. Choose a copy you installed yourself.".into());
        }
        crate::launcher::check_program_in(&folder, &m).await?;
        let dir = crate::downloads::install_folder(&app, &m);
        tokio::fs::create_dir_all(&dir).await.map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        let info = Installed {
            path: folder.to_string_lossy().into_owned(),
            addon: m.addon.clone(),
            source_id: m.source_id.clone(),
            linked: true,
            ..Installed::new(&id, "")
        };
        write_installed(&dir, &info).await.map_err(|e| e.to_string())
    }
}

/// A catalog id as a folder name: no path separators, nothing hidden or relative.
fn id_ok(id: &str) -> bool {
    !id.is_empty() && !id.contains(['/', '\\']) && !id.starts_with('.')
}

/// The folder and record of an installed catalog entry.
fn install_of(app: &AppHandle, id: &str) -> Option<(PathBuf, Installed)> {
    installed_in(&app_dirs(&app.state::<Library>())).into_iter().find(|(_, i)| i.id == id)
}

/// One release of a project, for the versions list of its details window.
#[derive(Debug, Clone, Serialize)]
pub struct AppVersion {
    pub version: String,
    pub channel: Channel,
    /// Unix seconds.
    pub published: Option<i64>,
    /// Bytes of this device's file, when known.
    pub size: Option<u64>,
    /// On this device: in use, or kept to switch back to.
    pub installed: bool,
    /// The version Play starts.
    pub current: bool,
}

/// What Romora can do with `id` on this device, counting a setup profile the project keeps in
/// its own repository, which the Store's list doesn't read up front.
#[tauri::command]
pub async fn app_support(id: String) -> Result<crate::catalog::Support, String> {
    let m = crate::catalog::find(&id).ok_or_else(|| format!("{id} is not in any enabled Addon"))?;
    Ok(crate::addons::with_profile(m).await.support(crate::catalog::current_platform()))
}

/// Every version of `id`: its releases (newest first) and the versions kept on this device.
/// Offline, only the ones on this device.
#[tauri::command]
pub async fn app_versions(app: AppHandle, id: String) -> Result<Vec<AppVersion>, String> {
    let m = crate::catalog::find(&id).ok_or_else(|| format!("{id} is not in any enabled Addon"))?;
    let platform = crate::catalog::current_platform();
    // The player's own copy has no version Romora knows of.
    let local = install_of(&app, &id).filter(|(_, i)| !i.linked);
    let mut current = local.as_ref().map(|(_, i)| i.clone());
    let kept = local.as_ref().map(|(dir, _)| kept_versions(dir)).unwrap_or_default();
    let mut out: Vec<AppVersion> = match crate::app_updates::releases_of(&m, crate::app_updates::RECENT).await {
        Ok(list) => list
            .iter()
            .map(|r| AppVersion {
                version: r.version.clone(),
                channel: r.channel,
                published: r.published,
                size: crate::addons::releases::pick(&m, r, platform).ok().map(|d| d.size).filter(|s| *s > 0),
                installed: false,
                current: false,
            })
            .collect(),
        Err(e) => {
            log::warn!("{id}: no release list ({e}); showing versions on this device");
            Vec::new()
        }
    };
    // Android says which release really is installed; the last download may not be.
    if cfg!(target_os = "android") {
        let (app, id) = (app.clone(), id.clone());
        current = tauri::async_runtime::spawn_blocking(move || crate::launcher::install::installed(&app, &id)).await.map_err(|e| e.to_string())?;
        if let (Some(i), Ok(list)) = (&mut current, crate::app_updates::releases_of(&m, crate::app_updates::RECENT).await) {
            i.version = crate::app_updates::release_name(i, &list);
        }
    }
    for local in current.iter().chain(kept.iter()) {
        let is_current = current.as_ref().is_some_and(|c| c.version == local.version);
        match out.iter_mut().find(|v| v.version == local.version) {
            Some(v) => {
                v.installed = true;
                v.current |= is_current;
            }
            None => out.push(AppVersion { version: local.version.clone(), channel: local.channel, published: None, size: None, installed: true, current: is_current }),
        }
    }
    Ok(out)
}

/// Installs release `version` of `id` beside the others; it becomes the one in use.
#[tauri::command(async)]
pub fn install_app_version(app: AppHandle, id: String, version: String) -> Result<(), String> {
    crate::app_updates::picked(&app, &id, &version);
    // On Android the record is of the last download, which the player may not have installed.
    if let Some((dir, info)) = install_of(&app, &id).filter(|_| !cfg!(target_os = "android")) {
        if info.version == version {
            return Ok(());
        }
        if kept_versions(&dir).iter().any(|k| k.version == version) {
            return switch_to(&dir, &info, &version);
        }
    }
    crate::downloads::queue_app_version(&app, &id, Some(version)).map(drop)
}

/// Puts a kept version of `id` in use. Settings and saves stay: they live outside the
/// release's files.
#[tauri::command]
pub fn use_app_version(app: AppHandle, id: String, version: String) -> Result<(), String> {
    let (dir, info) = install_of(&app, &id).ok_or_else(|| format!("{id} is not installed"))?;
    crate::app_updates::picked(&app, &id, &version);
    if info.version == version {
        return Ok(());
    }
    switch_to(&dir, &info, &version)
}

fn switch_to(dir: &Path, info: &Installed, version: &str) -> Result<(), String> {
    if cfg!(target_os = "android") {
        return Err("On Android an emulator is one app; install the version you want instead".into());
    }
    if !kept_versions(dir).iter().any(|k| k.version == version) {
        return Err(format!("Version {version} is not on this device"));
    }
    stash(dir, info)?;
    let back = unstash(dir, version)?;
    std::fs::write(dir.join(INSTALLED_FILE), serde_json::to_string_pretty(&back).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// Removes a kept version of `id`. The one in use is removed with `uninstall_app`.
#[tauri::command]
pub fn remove_app_version(app: AppHandle, id: String, version: String) -> Result<(), String> {
    let (dir, info) = install_of(&app, &id).ok_or_else(|| format!("{id} is not installed"))?;
    if info.version == version {
        return Err("That version is in use; pick another one first, or uninstall".into());
    }
    drop_version(&dir, &version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(dir: &Path, id: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let info = Installed { file: "a.zip".into(), path: dir.to_string_lossy().into(), ..Installed::new(id, "1") };
        std::fs::write(dir.join(INSTALLED_FILE), serde_json::to_string(&info).unwrap()).unwrap();
    }

    #[test]
    fn uninstalling_keeps_what_the_program_made_in_its_folder() {
        let dir = std::env::temp_dir().join(format!("romora-uninstall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (rel, body) in [("emu.exe", "x"), ("lib/a.dll", "x"), ("user/saves/game.sav", "mine"), (".versions/1.0/emu.exe", "old")] {
            std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
            std::fs::write(dir.join(rel), body).unwrap();
        }
        let info = Installed { files: vec!["emu.exe".into(), "lib/a.dll".into()], ..Installed::new("emu", "2.0") };
        std::fs::write(dir.join(INSTALLED_FILE), "{}").unwrap();
        remove_release(&dir, &info).unwrap();
        assert!(!dir.join("emu.exe").exists() && !dir.join("lib").exists() && !dir.join(VERSIONS_DIR).exists());
        assert!(!dir.join(INSTALLED_FILE).exists());
        assert_eq!(std::fs::read(dir.join("user/saves/game.sav")).unwrap(), b"mine", "saves stay");
        // With nothing of the program's own left, the folder goes too.
        std::fs::remove_dir_all(dir.join("user")).unwrap();
        std::fs::write(dir.join("emu.exe"), "x").unwrap();
        std::fs::write(dir.join(INSTALLED_FILE), "{}").unwrap();
        remove_release(&dir, &Installed { files: vec!["emu.exe".into()], ..Installed::new("emu", "2.0") }).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn a_linked_copy_is_found_and_forgetting_it_leaves_the_players_folder() {
        let root = std::env::temp_dir().join(format!("romora-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (ports, own) = (root.join("ports"), root.join("Games/Zelda64Recomp"));
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("save.bin"), b"mine").unwrap();
        let stub = ports.join("n64/zelda64recomp");
        std::fs::create_dir_all(&stub).unwrap();
        let info = Installed { path: own.to_string_lossy().into(), linked: true, ..Installed::new("zelda64recomp", "") };
        tauri::async_runtime::block_on(write_installed(&stub, &info)).unwrap();
        let found = installed_in(&[ports.clone()]);
        assert_eq!(found.len(), 1);
        assert!(found[0].1.linked);
        assert_eq!(Path::new(&found[0].1.path), own);
        tauri::async_runtime::block_on(forget(&stub)).unwrap();
        assert!(installed_in(&[ports]).is_empty());
        assert!(!stub.exists());
        assert_eq!(std::fs::read(own.join("save.bin")).unwrap(), b"mine", "the player's files are never touched");
        // Romora's own installs don't write the field at all.
        assert!(serde_json::to_value(Installed::new("x", "1")).unwrap().get("linked").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn android_counts_apps_android_has_installed() {
        let catalog = [("melonds".to_string(), Some("me.magnum.melonds".to_string())), ("azahar".to_string(), Some("org.azahar_emu.azahar".to_string())), ("ppsspp".to_string(), Some("org.ppsspp.ppsspp".to_string()))];
        let recorded = vec![
            Installed { file: "m.apk".into(), path: "/e/melonds/m.apk".into(), ..Installed::new("melonds", "1.0") },
            // Downloaded but never installed: not counted.
            Installed { file: "a.apk".into(), path: "/e/azahar/a.apk".into(), package: "org.azahar_emu.azahar".into(), ..Installed::new("azahar", "2") },
        ];
        let installed = [
            AndroidApp { package: "me.magnum.melonds".into(), version: "1.1".into(), icon: Some("data:image/png;base64,AA".into()), ..Default::default() },
            // Installed from a store, never through Romora.
            AndroidApp { package: "org.ppsspp.ppsspp".into(), version: "".into(), ..Default::default() },
        ];
        let apps = on_android(recorded, &catalog, &installed);
        assert_eq!(apps.iter().map(|a| (a.id.as_str(), a.version.as_str(), a.file.as_str())).collect::<Vec<_>>(), [("melonds", "1.1", "m.apk"), ("ppsspp", "", "")]);
        assert_eq!(apps[0].package, "me.magnum.melonds");
        assert_eq!(apps[0].icon.as_deref(), Some("data:image/png;base64,AA"), "the icon Android shows comes along");
        let saved = serde_json::to_value(Installed::new("x", "1")).unwrap();
        assert!(saved.get("icon").is_none(), "no icon is written into romora.json");
    }

    #[test]
    fn android_trusts_the_app_id_read_from_the_download() {
        // The catalog names the wrong app (or none): the id read from the APK still finds it.
        let catalog = [("skyemu".to_string(), Some("com.wrong.id".to_string())), ("newemu".to_string(), None)];
        let recorded = vec![
            Installed { file: "s.apk".into(), path: "/e/skyemu/s.apk".into(), package: "com.sky.SkyEmu".into(), ..Installed::new("skyemu", "3") },
            Installed { file: "n.apk".into(), path: "/e/newemu/n.apk".into(), package: "org.new.emu".into(), ..Installed::new("newemu", "1") },
        ];
        let installed = [AndroidApp { package: "com.sky.SkyEmu".into(), version: "3.1".into(), ..Default::default() }, AndroidApp { package: "org.new.emu".into(), version: "".into(), ..Default::default() }];
        let apps = on_android(recorded, &catalog, &installed);
        assert_eq!(apps.iter().map(|a| (a.id.as_str(), a.package.as_str())).collect::<Vec<_>>(), [("skyemu", "com.sky.SkyEmu"), ("newemu", "org.new.emu")]);
    }

    #[test]
    fn finds_flat_and_console_installs_but_not_inside_them() {
        let root = std::env::temp_dir().join(format!("romora-installed-in-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let recomps = root.join("recomps");
        record(&recomps.join("old"), "old");
        record(&recomps.join("n64").join("zelda64recomp"), "zelda64recomp");
        // An install's own subfolders are never searched, even if one holds a record.
        record(&recomps.join("old").join("nested"), "nested");
        // Hidden folders (download staging) are skipped.
        record(&recomps.join("n64").join(".banjo.download"), "banjo");
        let mut ids: Vec<_> = installed_in(&[recomps]).into_iter().map(|(_, i)| i.id).collect();
        ids.sort();
        assert_eq!(ids, ["old", "zelda64recomp"]);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn an_update_that_cannot_be_put_in_place_leaves_the_old_version() {
        let dir = std::env::temp_dir().join(format!("romora-undo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        for (rel, body) in [("emu.exe", "old"), ("lib/a.dll", "old"), ("game.sav", "mine")] {
            std::fs::write(dir.join(rel), body).unwrap();
        }
        let info = Installed { files: vec!["emu.exe".into(), "lib/a.dll".into()], ..Installed::new("emu", "1.0") };
        stash(&dir, &info).unwrap();
        // Half of the new version made it.
        std::fs::write(dir.join("emu.exe"), "new").unwrap();
        undo_stash(&dir, &info);
        assert_eq!(std::fs::read(dir.join("emu.exe")).unwrap(), b"old");
        assert_eq!(std::fs::read(dir.join("lib/a.dll")).unwrap(), b"old");
        assert_eq!(std::fs::read(dir.join("game.sav")).unwrap(), b"mine");
        assert!(kept_versions(&dir).is_empty());
        std::fs::remove_dir_all(dir).ok();
    }
}
