//! Installing a recomp or emulator from its latest GitHub release into the emulators or
//! recomps folder, one subfolder per catalog id. Work happens in a hidden `.<id>.download/`
//! next to it, which is then laid over the install folder: the release's files replace the
//! old version's and whatever the program saved there stays. A failed or paused install
//! never touches the copy already installed.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use super::error::Error;
use super::extract;
use super::fetch::Request;
use super::job::{Job, Kind, Step};
use super::recipe::{Source, Spec, StepReporter};
use super::verify::Digest;
use crate::apps::{self, Installed};
use crate::catalog::{self, Manifest};
use crate::library::{Library, sanitize};
use crate::platform::applications;
use crate::storage::Place;
use crate::virustotal::VirusTotal;

fn manifest(id: &str) -> Result<Manifest, Error> {
    catalog::bundled()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| Error::Source(format!("{id} is not in the catalog")))
}

/// A new job for catalog entry `id`; `accepted` as in `Spec::App`.
pub fn job(id: &str, accepted: Option<String>, now: i64) -> Result<Job, Error> {
    let m = manifest(id)?;
    let kind = match m.kind {
        catalog::Kind::Emulator => Kind::Emulator,
        catalog::Kind::Port => Kind::Recomp,
    };
    Ok(Job { title: m.name.clone(), ..Job::new(format!("app:{id}"), kind, Spec::App { id: id.to_string(), accepted }, now) })
}

fn target_dir(app: &AppHandle, m: &Manifest) -> PathBuf {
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

pub async fn source(app: &AppHandle, id: &str, accepted: Option<&str>) -> Result<Source, Error> {
    let m = manifest(id)?;
    let d = crate::github::resolve(&m, catalog::current_platform()).await?;
    // Checked before a byte is downloaded; its SHA-256 also checks files GitHub has no digest for.
    let scan = app.state::<VirusTotal>().check(&d).await;
    scan.allowed(accepted).map_err(Error::Flagged)?;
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
    let digest = d.digest.as_deref().and_then(Digest::parse).or(scan.sha256.map(Digest::Sha256));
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
    let staged = staging.clone();
    let path = tauri::async_runtime::spawn_blocking(move || unpack_download(&file_path, &staged))
        .await
        .map_err(|e| Error::Extract(e.to_string()))??;

    steps.step(Step::Install);
    let relative = path.strip_prefix(&staging).unwrap_or(&path).to_path_buf();
    let (from, to) = (staging.clone(), dir.clone());
    tauri::async_runtime::spawn_blocking(move || crate::storage::overlay(&from, &to))
        .await
        .map_err(|e| Error::Source(e.to_string()))?
        .map_err(Error::Source)?;
    let _ = tokio::fs::remove_dir_all(&staging).await;
    let unblock = dir.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || extract::allow_to_run(&unblock)).await;
    let path = dir.join(relative);
    // Android: the app id comes from the APK itself, so detection never rests on the catalog.
    let package = if applications::is_apk(&src.file) {
        let (handle, apk) = (app.clone(), path.clone());
        let read = tauri::async_runtime::spawn_blocking(move || applications::apk_package(&handle, &apk)).await.ok().flatten();
        let listed = m.build_for("android").and_then(|b| b.android.as_ref()).map(|a| a.package.as_str());
        if let (Some(read), Some(listed)) = (&read, listed) {
            if read != listed {
                log::warn!("{}: the APK's app id is {read}, the catalog says {listed}; using {read}", m.id);
            }
        }
        read.unwrap_or_default()
    } else {
        String::new()
    };
    let info = Installed {
        id: m.id.clone(),
        version: src.version.clone().unwrap_or_default(),
        file: src.file.clone(),
        path: path.to_string_lossy().into_owned(),
        package,
    };
    apps::write_installed(&dir, &info).await?;
    if applications::is_apk(&src.file) {
        // Android: the emulator is an app of its own. Its install screen opens now; the player
        // confirms there, and Romora sees it as installed once Android has it.
        let (handle, apk) = (app.clone(), PathBuf::from(&info.path));
        tauri::async_runtime::spawn_blocking(move || applications::open_installer(&handle, &apk))
            .await
            .map_err(|e| Error::Source(e.to_string()))?
            .map_err(Error::Source)?;
    }
    Ok(())
}

/// Turns a downloaded file in `staging` into what gets installed: an archive is unpacked into
/// `staging/app`, anything else (AppImage, exe, apk) is kept as it is. Returns the path the
/// install records. Blocking. The catalog verification in CI runs this same step.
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

pub async fn discard(app: &AppHandle, id: &str) {
    if let Ok(m) = manifest(id) {
        let _ = tokio::fs::remove_dir_all(staging(&target_dir(app, &m))).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_inside_the_archive_is_unpacked_too() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("romora-nested-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(&root).unwrap();
        let zip_of = |path: &Path, name: &str, data: &[u8]| {
            let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
            w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(data).unwrap();
            w.finish().unwrap();
        };
        let inner = root.join("inner.zip");
        zip_of(&inner, "Game/Game.x86_64", b"elf");
        let outer = root.join("Game-Linux.zip");
        zip_of(&outer, "Game.zip", &std::fs::read(&inner).unwrap());
        let out = unpack_download(&outer, &root).unwrap();
        assert!(out.join("Game/Game.x86_64").is_file());
        assert!(!out.join("Game.zip").exists(), "the inner archive is removed once unpacked");
        std::fs::remove_dir_all(root).ok();
    }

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
        let port = catalog::bundled().into_iter().find(|m| m.id == "zelda64recomp").unwrap();
        let preferred = preferred_dir(&recomps, &port);
        assert_eq!(preferred, recomps.join("n64"));
        assert_eq!(install_dir(&dirs, &preferred, "zelda64recomp"), recomps.join("n64").join("zelda64recomp"));
        // A flat install from before console folders is updated where it is.
        std::fs::create_dir_all(recomps.join("zelda64recomp")).unwrap();
        std::fs::write(recomps.join("zelda64recomp").join(apps::INSTALLED_FILE), RECORD.replace("ID", "zelda64recomp")).unwrap();
        assert_eq!(install_dir(&dirs, &preferred, "zelda64recomp"), recomps.join("zelda64recomp"));
        // Emulators stay flat.
        let emu = catalog::bundled().into_iter().find(|m| m.kind == catalog::Kind::Emulator).unwrap();
        assert_eq!(preferred_dir(&root, &emu), root);
        std::fs::remove_dir_all(root).ok();
    }
}
