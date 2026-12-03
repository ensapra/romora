//! Installing a recomp or emulator from its latest GitHub release into the emulators or
//! recomps folder, one subfolder per catalog id. Work happens in `<id>.download/` next to
//! it, which is then swapped in, so a failed or paused install never breaks the old copy.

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
use crate::storage::Place;

fn manifest(id: &str) -> Result<Manifest, Error> {
    catalog::bundled()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| Error::Source(format!("{id} is not in the catalog")))
}

/// A new job for catalog entry `id`.
pub fn job(id: &str, now: i64) -> Result<Job, Error> {
    let m = manifest(id)?;
    let kind = match m.kind {
        catalog::Kind::Emulator => Kind::Emulator,
        catalog::Kind::Recomp => Kind::Recomp,
    };
    Ok(Job { title: m.name.clone(), ..Job::new(format!("app:{id}"), kind, Spec::App { id: id.to_string() }, now) })
}

fn target_dir(app: &AppHandle, m: &Manifest) -> PathBuf {
    let place = match m.kind {
        catalog::Kind::Emulator => Place::Emulators,
        catalog::Kind::Recomp => Place::Recomps,
    };
    app.state::<Library>().folder(place).join(&m.id)
}

fn staging(dir: &Path) -> PathBuf {
    let mut name = dir.file_name().unwrap_or_default().to_os_string();
    name.push(".download");
    dir.with_file_name(name)
}

pub async fn source(app: &AppHandle, id: &str) -> Result<Source, Error> {
    let m = manifest(id)?;
    let d = crate::github::resolve(&m, catalog::current_platform()).await?;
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
    })
}

pub async fn install(app: &AppHandle, id: &str, src: &Source, steps: &dyn StepReporter) -> Result<(), Error> {
    let m = manifest(id)?;
    let dir = target_dir(app, &m);
    let staging = staging(&dir);
    let file_path = staging.join(&src.file);
    tokio::fs::rename(&src.part, &file_path).await?;

    let path = if extract::is_archive(&src.file) {
        steps.step(Step::Extract);
        let (zip, out) = (file_path.clone(), staging.join("app"));
        tauri::async_runtime::spawn_blocking(move || extract::unpack(&zip, &out))
            .await
            .map_err(|e| Error::Extract(e.to_string()))??
    } else {
        if src.file.to_lowercase().ends_with(".appimage") {
            extract::make_executable(&file_path);
        }
        file_path
    };

    steps.step(Step::Install);
    let relative = path.strip_prefix(&staging).unwrap_or(&path).to_path_buf();
    if dir.exists() {
        tokio::fs::remove_dir_all(&dir).await?;
    }
    tokio::fs::rename(&staging, &dir).await?;
    let info = Installed {
        id: m.id.clone(),
        version: src.version.clone().unwrap_or_default(),
        file: src.file.clone(),
        path: dir.join(relative).to_string_lossy().into_owned(),
    };
    apps::write_installed(&dir, &info).await?;
    // An older copy in another folder would show up twice.
    for d in apps::app_dirs(&app.state::<Library>()) {
        let old = d.join(&m.id);
        if old != dir && old.join(apps::INSTALLED_FILE).is_file() {
            let _ = tokio::fs::remove_dir_all(old).await;
        }
    }
    Ok(())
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
        assert_eq!(staging(Path::new("/e/ares")), Path::new("/e/ares.download"));
        assert_eq!(staging(Path::new("/e/n64.recomp")), Path::new("/e/n64.recomp.download"));
    }
}
