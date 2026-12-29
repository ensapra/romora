//! Installing a recomp or emulator from a release its Addon (or its forge) lists into the
//! emulators or recomps folder, one subfolder per catalog id. Work happens in a hidden
//! `.<id>.download/` next to it. When it is ready, the version in use moves to the install's
//! `.versions/` folder (see `apps`) and the new release's files are laid over the install
//! folder, so whatever the program saved there stays. A failed or paused install never
//! touches the copy already installed.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use super::error::Error;
use super::extract;
use super::fetch::Request;
use super::job::{Job, Kind, Step};
use super::recipe::{Source, Spec, StepReporter};
use super::verify::Digest;
use crate::apps::{self, Installed};
use crate::addons::releases::{self, Channel};
use crate::catalog::{self, Manifest};
use crate::launcher::Launcher;
use crate::library::{Library, sanitize};
use crate::platform::applications;
use crate::storage::Place;

fn manifest(id: &str) -> Result<Manifest, Error> {
    catalog::find(id).ok_or_else(|| Error::Source(format!("{id} is not in any enabled Addon")))
}

/// A new job for catalog entry `id`; `version` as in `Spec::App`.
pub fn job(id: &str, version: Option<String>, now: i64) -> Result<Job, Error> {
    let m = manifest(id)?;
    if m.store_page(catalog::current_platform()).is_some() {
        return Err(Error::Source(format!("{} installs from its store page, not through Romora", m.name)));
    }
    if !m.support(catalog::current_platform()).install {
        return Err(Error::Source(m.support(catalog::current_platform()).notes.join(" ")));
    }
    let kind = match m.kind {
        catalog::Kind::Emulator => Kind::Emulator,
        catalog::Kind::Port => Kind::Recomp,
    };
    Ok(Job { title: m.name.clone(), ..Job::new(format!("app:{id}"), kind, Spec::App { id: id.to_string(), version }, now) })
}

/// The release channel an install of `id` follows: what is installed keeps its channel, so
/// an update never switches it; a new install starts on the default.
fn channel_of(app: &AppHandle, id: &str) -> Option<Channel> {
    let lib = app.state::<Library>();
    apps::installed_in(&apps::app_dirs(&lib)).into_iter().find(|(_, i)| i.id == id).map(|(_, i)| i.channel)
}

pub(crate) fn target_dir(app: &AppHandle, m: &Manifest) -> PathBuf {
    let place = match m.kind {
        catalog::Kind::Emulator => Place::Emulators,
        catalog::Kind::Port => Place::Recomps,
    };
    let lib = app.state::<Library>();
    install_dir(&apps::app_dirs(&lib), &preferred_dir(&lib.folder(place), m), &m.id)
}

/// The folder a new install goes in: emulators straight in their folder, ports in their
/// first game's console folder (RomM platform slug), the same layout as the catalog.
fn preferred_dir(root: &Path, m: &Manifest) -> PathBuf {
    match (m.kind, m.games.first()) {
        (catalog::Kind::Port, Some(game)) => root.join(sanitize(&game.platform)),
        _ => root.to_path_buf(),
    }
}

/// Where to install `id`: over Romora's own earlier install if there is one (an update keeps
/// whatever the program saved in its folder), else a new folder that nothing else is using.
/// A folder Romora didn't make is never written into.
fn install_dir(dirs: &[PathBuf], preferred: &Path, id: &str) -> PathBuf {
    if let Some((existing, _)) = apps::installed_in(dirs).into_iter().find(|(_, info)| info.id == id) {
        return existing;
    }
    let mut dir = preferred.join(id);
    let mut n = 1;
    while dir.exists() {
        n += 1;
        dir = preferred.join(format!("{id}-{n}"));
    }
    dir
}

fn staging(dir: &Path) -> PathBuf {
    dir.with_file_name(format!(".{}.download", dir.file_name().unwrap_or_default().to_string_lossy()))
}

pub async fn source(app: &AppHandle, id: &str, version: Option<&str>) -> Result<Source, Error> {
    let m = manifest(id)?;
    let d = releases::resolve(&m, catalog::current_platform(), channel_of(app, id), version).await.map_err(Error::Source)?;
    let staging = staging(&target_dir(app, &m));
    let file = sanitize(&d.file);
    let part = staging.join(format!("{file}.part"));
    // A newer release since the last attempt leaves an older partial file behind.
    if let Ok(mut entries) = tokio::fs::read_dir(&staging).await {
        while let Ok(Some(e)) = entries.next_entry().await {
            if e.path() != part {
                let _ = tokio::fs::remove_dir_all(e.path()).await;
                let _ = tokio::fs::remove_file(e.path()).await;
            }
        }
    }
    let digest = d.digest.as_deref().and_then(Digest::parse);
    let mut steps = vec![Step::Download];
    if digest.is_some() {
        steps.push(Step::Verify);
    }
    if extract::is_archive(&file) {
        steps.push(Step::Extract);
    }
    steps.push(Step::Install);
    Ok(Source {
        request: Request { url: d.url, bearer: None },
        part,
        file,
        digest,
        steps,
        version: Some(d.version),
        size_hint: d.size,
        channel: Some(d.channel),
    })
}

pub async fn install(app: &AppHandle, id: &str, src: &Source, steps: &dyn StepReporter) -> Result<(), Error> {
    let m = manifest(id)?;
    let dir = target_dir(app, &m);
    let staging = staging(&dir);
    let file_path = staging.join(&src.file);
    tokio::fs::rename(&src.part, &file_path).await?;

    if extract::is_archive(&src.file) {
        steps.step(Step::Extract);
    }
    let (file, stage) = (file_path.clone(), staging.clone());
    let path = tauri::async_runtime::spawn_blocking(move || unpack_download(&file, &stage))
        .await
        .map_err(|e| Error::Extract(e.to_string()))??;
    steps.step(Step::Install);
    // Android: the app id comes from the APK itself, so detection never rests on the catalog.
    let package = if applications::is_apk(&src.file) {
        let (handle, apk) = (app.clone(), path.clone());
        let file = tauri::async_runtime::spawn_blocking(move || applications::apk_file(&handle, &apk)).await.unwrap_or_default();
        // A source that knows the developer's signing key: any other signer is refused.
        if let Some(expected) = m.build_for("android").and_then(|b| b.signer.as_deref()) {
            match applications::signed_by(&file.signers, expected) {
                Some(false) => {
                    let _ = tokio::fs::remove_file(&path).await;
                    return Err(Error::Source(format!(
                        "The downloaded {} app is not signed by its developer's key, so Romora didn't install it.",
                        m.name
                    )));
                }
                None => log::warn!("{}: could not read the APK's signature to check it", m.id),
                Some(true) => {}
            }
        }
        let read = file.package;
        let listed = m.build_for("android").and_then(|b| b.android.as_ref()).map(|a| a.package.as_str());
        if let (Some(read), Some(listed)) = (&read, listed) {
            if read != listed {
                log::warn!("{}: the APK's app id is {read}, the catalog says {listed}; using {read}", m.id);
            }
        }
        let package = read.unwrap_or_default();
        // A copy Android won't let this one replace: the player is asked to uninstall it first.
        // The APK waits as the finished download it is, so going on doesn't fetch it again.
        if !package.is_empty() {
            let (handle, id, package, apk) = (app.clone(), m.id.clone(), package.clone(), path.clone());
            let clash = tauri::async_runtime::spawn_blocking(move || crate::platform::patched::clashes(&handle, &id, &package, &apk))
                .await
                .map_err(|e| Error::Source(e.to_string()))??;
            if clash {
                tokio::fs::rename(&path, &src.part).await?;
                return Err(Error::Clash(m.name.clone()));
            }
        }
        package
    } else {
        String::new()
    };
    let relative = path.strip_prefix(&staging).unwrap_or(&path).to_path_buf();
    let files = apps::list_files(&staging);
    let previous: Option<Installed> = apps::installed_in(&apps::app_dirs(&app.state::<Library>())).into_iter().find(|(_, i)| i.id == m.id).map(|(_, i)| i);
    let (from, to) = (staging.clone(), dir.clone());
    let android = applications::is_apk(&src.file);
    // How the app on the device names its release stays known until this one is installed.
    let on_device = previous.as_ref().and_then(|i| i.on_device.clone());
    // Its files can't be replaced under a running game.
    while !android && app.try_state::<Launcher>().is_some_and(|l| l.is_playing_with(id)) {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    tauri::async_runtime::spawn_blocking(move || {
        // The version in use is kept (except on Android, where the app is one version).
        let Some(old) = previous.filter(|_| !android) else { return crate::storage::overlay(&from, &to) };
        // An update that can't be put in place leaves the version that was there.
        apps::stash(&to, &old)
            .and_then(|()| crate::storage::overlay(&from, &to))
            .inspect_err(|_| apps::undo_stash(&to, &old))
    })
    .await
    .map_err(|e| Error::Source(e.to_string()))?
    .map_err(Error::Source)?;
    let _ = tokio::fs::remove_dir_all(&staging).await;
    let unblock = dir.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || extract::allow_to_run(&unblock)).await;
    let path = dir.join(relative);
    let mut info = Installed {
        on_device,
        file: src.file.clone(),
        path: path.to_string_lossy().into_owned(),
        package,
        addon: m.addon.clone(),
        source_id: m.source_id.clone(),
        channel: src.channel.unwrap_or_default(),
        files,
        ..Installed::new(&m.id, &src.version.clone().unwrap_or_default())
    };
    apps::write_installed(&dir, &info).await?;
    // The same version again is not kept twice, and old versions don't pile up.
    let _ = apps::drop_version(&dir, &info.version);
    apps::prune(&dir, apps::KEEP_VERSIONS);
    // A port whose release doesn't carry its setup profile gets the one its Addon keeps.
    if m.kind == catalog::Kind::Port {
        write_profile(&m, &dir).await;
    }
    if applications::is_apk(&src.file) {
        // Android: the emulator is an app of its own. Its install screen opens now and the
        // player confirms there; once it closes, Android says whether it really installed.
        let (handle, apk, name) = (app.clone(), PathBuf::from(&info.path), m.name.clone());
        let installed = tauri::async_runtime::spawn_blocking(move || applications::open_installer(&handle, &apk, &name))
            .await
            .map_err(|e| Error::Source(e.to_string()))?
            .map_err(Error::Source)?;
        if !installed {
            return Err(Error::Source(format!("{} wasn't installed: Android's install screen was closed without installing it. Try again to install it.", m.name)));
        }
        let (handle, package) = (app.clone(), info.package.clone());
        let found = tauri::async_runtime::spawn_blocking(move || applications::installed_packages(&handle, &[package])).await.unwrap_or_default();
        if let Some(found) = found.into_iter().next() {
            info.on_device = Some(apps::OnDevice { release: info.version.clone(), reported: found.version });
            apps::write_installed(&dir, &info).await?;
        }
    }
    Ok(())
}

/// Unpacks a download in `staging`: an archive into `staging/app` (and an archive that is
/// the only thing inside it too), an AppImage made executable. Returns what to record as
/// the install's path.
pub fn unpack_download(file: &Path, staging: &Path) -> Result<PathBuf, Error> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    if extract::is_archive(&name) {
        let out = extract::unpack(file, &staging.join("app"))?;
        // Some projects zip up their tarball (the N64Recomp ports' `.zip` holds one `.tar.gz`,
        // so its programs keep their execute bits): unpack that too.
        if let Some(inner) = only_archive_in(&out) {
            crate::archive::unpack(&inner, &out).map_err(Error::Extract)?;
            std::fs::remove_file(&inner).ok();
        }
        return Ok(out);
    }
    if name.to_lowercase().ends_with(".appimage") {
        extract::make_executable(file);
    }
    Ok(file.to_path_buf())
}

/// The archive that is the only thing in `dir`, if so.
fn only_archive_in(dir: &Path) -> Option<PathBuf> {
    let mut entries = std::fs::read_dir(dir).ok()?.flatten();
    let only = entries.next()?;
    let name = only.file_name().to_string_lossy().into_owned();
    (entries.next().is_none() && only.file_type().ok()?.is_file() && extract::is_archive(&name)).then(|| only.path())
}

const PROFILE_FILE: &str = "recomplauncher.json";

fn has_own_profile(dir: &Path, depth: usize) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries.flatten().any(|e| {
        let name = e.file_name();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            depth < 3 && name != apps::VERSIONS_DIR && has_own_profile(&e.path(), depth + 1)
        } else {
            depth > 0 && name == PROFILE_FILE
        }
    })
}

/// Writes the Addon's copy of the setup profile (else the one in the project's repository) as
/// `recomplauncher.json` when the release has none of its own. A release's own profile always wins.
async fn write_profile(m: &Manifest, dir: &Path) {
    if has_own_profile(dir, 0) {
        return;
    }
    let profile = match crate::addons::addon_profile(m).await {
        Some(p) => Some(p),
        None => match &m.profile {
            Some(p) => Some(p.clone()),
            None => crate::addons::repo_profile(m).await,
        },
    };
    if let Some(p) = profile.filter(|p| p.is_object()) {
        if let Ok(text) = serde_json::to_string_pretty(&p) {
            let _ = tokio::fs::write(dir.join(PROFILE_FILE), text).await;
        }
    }
}

pub async fn discard(app: &AppHandle, id: &str) {
    if let Ok(m) = manifest(id) {
        let _ = tokio::fs::remove_dir_all(staging(&target_dir(app, &m))).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_sits_next_to_the_install() {
        assert_eq!(staging(Path::new("/e/ares")), Path::new("/e/.ares.download"));
    }

    #[test]
    fn installs_over_own_folder_and_never_into_others() {
        let root = std::env::temp_dir().join(format!("romora-installdir-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let (emu, legacy) = (root.join("emulators"), root.join("apps"));
        let dirs = vec![emu.clone(), legacy.clone()];
        assert_eq!(install_dir(&dirs, &emu, "ares"), emu.join("ares"));
        // Somebody else's folder with that name: pick a fresh one.
        std::fs::create_dir_all(emu.join("ares")).unwrap();
        assert_eq!(install_dir(&dirs, &emu, "ares"), emu.join("ares-2"));
        // Romora's own earlier install, even in the legacy folder: update it in place.
        std::fs::create_dir_all(legacy.join("ares")).unwrap();
        std::fs::write(legacy.join("ares").join(apps::INSTALLED_FILE), RECORD.replace("ID", "ares")).unwrap();
        assert_eq!(install_dir(&dirs, &emu, "ares"), legacy.join("ares"));
        std::fs::remove_dir_all(root).ok();
    }

    const RECORD: &str = r#"{"id":"ID","version":"1","file":"a.zip","path":"x"}"#;

    #[test]
    fn ports_go_in_console_folders_and_old_flat_installs_stay_put() {
        let root = std::env::temp_dir().join(format!("romora-portdir-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let recomps = root.join("recomps");
        let dirs = vec![recomps.clone()];
        let port = catalog::tests::profile("zelda64recomp");
        let preferred = preferred_dir(&recomps, &port);
        assert_eq!(preferred, recomps.join("n64"));
        assert_eq!(install_dir(&dirs, &preferred, "zelda64recomp"), recomps.join("n64").join("zelda64recomp"));
        // A flat install from before console folders is updated where it is.
        std::fs::create_dir_all(recomps.join("zelda64recomp")).unwrap();
        std::fs::write(recomps.join("zelda64recomp").join(apps::INSTALLED_FILE), RECORD.replace("ID", "zelda64recomp")).unwrap();
        assert_eq!(install_dir(&dirs, &preferred, "zelda64recomp"), recomps.join("zelda64recomp"));
        // Emulators stay flat.
        let emu = catalog::tests::profile("duckstation");
        assert_eq!(preferred_dir(&root, &emu), root);
        std::fs::remove_dir_all(root).ok();
    }
}
