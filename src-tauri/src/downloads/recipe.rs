//! What a job downloads and how it is installed. Each kind of download (a game from RomM, a
//! recomp or emulator from GitHub) lives in its own module; this enum is the one place that
//! knows them all, and what gets saved to disk so a job can be resumed later.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use super::error::Error;
use super::fetch::Request;
use super::job::Step;
use super::verify::Digest;
use super::{app, game};
use crate::romm::Rom;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Spec {
    /// A ROM from RomM. The whole record is kept so a resume needs no game list.
    Game { rom: Rom },
    /// A recomp or emulator from the catalog.
    App {
        id: String,
        /// A release the player picked; else the newest in the channel it follows.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<String>,
    },
    /// A save file synced with RomM (`save:<game id>/<file>`). Save sync does the transfer
    /// itself and reports it here; retrying syncs the game again.
    Save { game_id: String },
}

impl Spec {
    /// Whether a job with this spec can carry on where one with `other` stopped.
    pub fn same_file(&self, other: &Spec) -> bool {
        match (self, other) {
            (Spec::App { version: a, .. }, Spec::App { version: b, .. }) => a == b,
            _ => true,
        }
    }
}

/// Where to fetch from, resolved fresh each time a job starts (tokens and release links expire).
#[derive(Debug, Clone)]
pub struct Source {
    pub request: Request,
    /// Partial download, kept between sessions.
    pub part: PathBuf,
    /// The file's own name once complete.
    pub file: String,
    pub digest: Option<Digest>,
    pub steps: Vec<Step>,
    /// Shown under the title (for apps, the release being installed).
    pub version: Option<String>,
    /// Expected size before the server says.
    pub size_hint: u64,
    /// Apps: the release channel of what is being installed.
    pub channel: Option<crate::addons::releases::Channel>,
}

/// Lets an install report which step it is on.
pub trait StepReporter: Sync {
    fn step(&self, step: Step);
}

impl Spec {
    pub async fn source(&self, app: &AppHandle) -> Result<Source, Error> {
        match self {
            Spec::Game { rom } => game::source(app, rom).await,
            Spec::App { id, version } => app::source(app, id, version.as_deref()).await,
            Spec::Save { .. } => Err(Error::Source("Saves sync on their own".into())),
        }
    }

    /// Everything after the download (and checksum): unpack, move into place, record it.
    pub async fn install(&self, app: &AppHandle, src: &Source, steps: &dyn StepReporter) -> Result<(), Error> {
        match self {
            Spec::Game { rom } => game::install(app, rom, src, steps).await,
            Spec::App { id, .. } => app::install(app, id, src, steps).await,
            Spec::Save { .. } => Ok(()),
        }
    }

    /// Deletes anything a cancelled job left behind.
    pub async fn discard(&self, app: &AppHandle) {
        match self {
            Spec::Game { rom } => game::discard(app, rom).await,
            Spec::App { id, .. } => app::discard(app, id).await,
            Spec::Save { .. } => {}
        }
    }
}

/// `Game.zip` → `Game.zip.part`, so `Game.zip` and `Game.7z` never share a temp file.
pub fn part_path(target: &std::path::Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    target.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn part_names_keep_the_extension() {
        assert_eq!(part_path(Path::new("/r/snes/Game.zip")), Path::new("/r/snes/Game.zip.part"));
        assert_ne!(part_path(Path::new("/r/Game.v1.1.zip")), part_path(Path::new("/r/Game.v1.1.7z")));
    }

    #[test]
    fn spec_round_trips() {
        let s = Spec::App { id: "ares".into(), version: None };
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(json, r#"{"type":"app","id":"ares"}"#);
        assert!(matches!(serde_json::from_str::<Spec>(&json).unwrap(), Spec::App { id, version: None } if id == "ares"));
    }
}
