//! Downloading a game from RomM into the games folder.

use tauri::{AppHandle, Manager};

use super::error::Error;
use super::fetch::Request;
use super::job::{Job, Kind, Step};
use super::recipe::{Source, Spec, StepReporter, part_path};
use crate::library::Library;
use crate::romm::{self, Rom};

/// A new job for `rom`.
pub fn job(rom: Rom, now: i64) -> Job {
    let title = rom.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| rom.fs_name.clone());
    let subtitle = rom.platform_display_name.clone().unwrap_or_else(|| rom.platform_slug.clone());
    let total = rom.fs_size_bytes;
    Job { title, subtitle, total, ..Job::new(format!("romm:{}", rom.id), Kind::Game, Spec::Game { rom }, now) }
}

pub async fn source(app: &AppHandle, rom: &Rom) -> Result<Source, Error> {
    let lib = app.state::<Library>();
    let auth = lib.romm_auth().await?;
    let target = lib.rom_local_path(rom);
    Ok(Source {
        request: Request {
            url: format!("{}{}", auth.url, romm::content_path(rom)),
            bearer: Some(auth.access_token.clone()),
        },
        part: part_path(&target),
        file: target.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        digest: None,
        steps: vec![Step::Download, Step::Install],
        version: None,
        size_hint: rom.fs_size_bytes,
        channel: None,
    })
}

pub async fn install(app: &AppHandle, rom: &Rom, src: &Source, steps: &dyn StepReporter) -> Result<(), Error> {
    steps.step(Step::Install);
    // The games folder may have moved while the job was paused; the part file moved with it.
    let target = app.state::<Library>().rom_local_path(rom);
    let part = if src.part.is_file() { src.part.clone() } else { part_path(&target) };
    if let Some(dir) = target.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    tokio::fs::rename(&part, &target).await?;
    Ok(())
}

pub async fn discard(app: &AppHandle, rom: &Rom) {
    let target = app.state::<Library>().rom_local_path(rom);
    let _ = tokio::fs::remove_file(part_path(&target)).await;
}
