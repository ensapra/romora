//! Changing the playthrough a game's saves belong to.
//!
//! This device's save is synced into the playthrough being left, then set aside into the
//! backups, and the other playthrough's save comes down (none for a new one: the game starts
//! fresh). What the game's programs still hold in their own folders is noted, so the next
//! launch clears it (`left_saves`). A switch that fails leaves everything as it was.

use std::path::Path;
use std::time::SystemTime;

use tauri::{AppHandle, Emitter, Manager};

use super::{chosen, load, remote_for, store, target};
use crate::config::RommAuth;
use crate::launcher::{Launcher, Waiting};
use crate::left_saves;
use crate::library::Library;
use crate::romm::Rom;
use crate::romm_channels::{self as channels, DEFAULT_LABEL};
use crate::saves;

/// The playthrough a game goes to.
pub(super) enum To {
    /// The one other RomM apps use, which RomM may not have made yet.
    Default,
    Channel(String),
    /// A new, empty one with this name.
    New(String),
}

const PLAYING: &str = "Finish playing before changing playthrough.";

pub(super) async fn switch(app: &AppHandle, lib: &Library, id: &str, to: To) -> Result<saves::Report, String> {
    let launcher = app.state::<Launcher>();
    if launcher.is_playing() {
        return Err(PLAYING.into());
    }
    // Saves the last session left waiting (Android) belong to the playthrough being left.
    match crate::launcher::collect_waiting_saves(app, id).await.map_err(|e| format!("The last session's saves have to come back before changing playthrough. {e}"))? {
        Waiting::Collected | Waiting::NoFolder => {}
        Waiting::StillOpen => return Err("The game is still open. Close it, then change playthrough.".into()),
        // They would be taken for the other playthrough's once Romora can see them.
        Waiting::Locked(why) => return Err(format!("The last session's saves have to come back before changing playthrough. {why}")),
    }
    let _guard = saves::SYNC_LOCK.lock().await;
    if launcher.is_playing() {
        return Err(PLAYING.into());
    }
    saves::ready_to_change(lib)?;
    let Some((auth, root, rom, file_id)) = target(lib, id).await? else { return Err("This game's saves don't use playthroughs".into()) };
    let report = change(&auth, &root, &rom, file_id, to, &saves::InDownloads(&lib.app_handle)).await?;
    // They are in the playthrough that was left.
    if launcher.records.get(id).pending_sync.is_some() {
        launcher.records.update(id, |r| r.saves_are_back())?;
    }
    let _ = app.emit("saves-synced", &report);
    Ok(report)
}

/// The switch itself. The caller holds SYNC_LOCK.
pub(super) async fn change(auth: &RommAuth, root: &Path, rom: &Rom, file_id: i64, to: To, transfers: &(dyn saves::Transfers + Sync)) -> Result<saves::Report, String> {
    let sync = || async {
        let remote = remote_for(auth, root, rom).await?;
        saves::sync_rom_reporting(&remote, root, rom, &Default::default(), transfers).await
    };
    // Everything that can refuse comes before RomM makes a new playthrough.
    let list = channels::list(auth, file_id).await?.ok_or("This RomM server doesn't support playthroughs")?;
    let entries_before = load(root);
    let previous = entries_before.get(&rom.id).and_then(|e| e.channel.clone());
    let picked = match &to {
        To::Default => None,
        To::Channel(id) if list.iter().any(|c| &c.id == id) => Some(id.clone()),
        To::Channel(_) => return Err("That playthrough is no longer on RomM".into()),
        // An empty one with that name is left from a try that failed: it is the one to use.
        To::New(label) => match list.iter().find(|c| &c.label == label) {
            Some(c) if c.is_empty() && c.label != DEFAULT_LABEL => Some(c.id.clone()),
            Some(_) => return Err(format!("This game already has a playthrough called “{label}”")),
            None if label == DEFAULT_LABEL => return Err(format!("This game already has a playthrough called “{label}”")),
            None => None,
        },
    };
    let to_new = matches!(to, To::New(_)) && picked.is_none();
    // If a server channel was deleted, preserve its local copy in backups and let the
    // player explicitly choose another. Never upload that copy into a fallback channel.
    if previous.as_deref().is_none_or(|id| chosen(&list, Some(id)).is_some()) {
        let before = sync().await.map_err(|e| format!("This playthrough's save could not sync first: {e}"))?;
        if !before.conflicts.is_empty() || !before.gone_from_romm.is_empty() {
            return Err("Choose what happens to this playthrough's save first (Play asks), then change.".into());
        }
        if !to_new && picked == previous {
            return Ok(before);
        }
    }
    let picked = match to {
        To::New(label) if picked.is_none() => Some(channels::create(auth, file_id, &label).await?.id),
        _ => picked,
    };

    let dir = saves::game_dir(root, rom);
    let records_before = saves::load_records(root);
    let noted_before = left_saves::Before::take(&dir);
    let mut copies: Vec<(String, Vec<u8>, Option<SystemTime>)> = Vec::new();
    for (name, path) in saves::local_files(&dir) {
        let modified = path.metadata().and_then(|m| m.modified()).ok();
        copies.push((name, std::fs::read(path).map_err(|e| e.to_string())?, modified));
    }
    let result = async {
        // First, so nothing is brought back from a program's folder from here on.
        left_saves::note(&dir)?;
        saves::set_aside(root, rom)?;
        crate::save_files::forget_used(&dir)?;
        saves::forget_records(root, rom.id)?;
        let mut entries = entries_before.clone();
        entries.entry(rom.id).or_default().channel = picked;
        store(root, &entries)?;
        sync().await
    }
    .await;
    let Err(error) = result else { return result };
    // A failed download or metadata write leaves the previous playthrough playable. Its name
    // goes back first: its save must never sit under another playthrough.
    let undo = || {
        store(root, &entries_before)?;
        saves::set_aside(root, rom)?;
        for (name, bytes, modified) in &copies {
            let path = dir.join(name);
            saves::write_atomic(&path, bytes)?;
            if let Some(t) = modified {
                let _ = std::fs::File::options().write(true).open(&path).and_then(|f| f.set_modified(*t));
            }
        }
        saves::save_records(root, &records_before)?;
        noted_before.put_back()
    };
    Err(match undo() {
        Ok(()) => error,
        Err(e) => format!("{error}. The playthrough you had could not be put back ({e}); its save is in the backups."),
    })
}
