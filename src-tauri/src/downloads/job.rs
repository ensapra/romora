//! A download job: what it fetches, which steps it goes through and where it stands.
//! Jobs are saved to disk so an unfinished one picks up where it was after a restart.

use serde::{Deserialize, Serialize};

use super::recipe::Spec;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Download,
    Verify,
    Extract,
    Install,
    /// A save going to RomM.
    Upload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Queued,
    Running,
    Paused,
    Failed,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Game,
    Emulator,
    Recomp,
    /// A save sent to or brought from RomM during a sync.
    Save,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    /// `romm:<id>` for games, `app:<catalog id>` for recomps and emulators.
    pub id: String,
    pub title: String,
    /// Console for games, version for apps once known.
    pub subtitle: String,
    pub kind: Kind,
    pub spec: Spec,
    pub status: Status,
    pub steps: Vec<Step>,
    pub step: Step,
    pub received: u64,
    pub total: u64,
    pub error: Option<String>,
    /// ETag or Last-Modified of the file being downloaded, sent back in `If-Range` on resume.
    pub validator: Option<String>,
    /// Unix seconds.
    pub added: i64,
    pub finished: Option<i64>,
    /// Someone pressed Play and waits for it: it starts right away, beside the others. Until it
    /// has started; paused and resumed it takes its turn.
    #[serde(skip)]
    pub awaited: bool,
}

impl Job {
    /// A queued job with no title or size yet; callers fill those in.
    pub fn new(id: String, kind: Kind, spec: Spec, now: i64) -> Self {
        Job {
            id,
            title: String::new(),
            subtitle: String::new(),
            kind,
            spec,
            status: Status::Queued,
            steps: vec![Step::Download, Step::Install],
            step: Step::Download,
            received: 0,
            total: 0,
            error: None,
            validator: None,
            added: now,
            finished: None,
            awaited: false,
        }
    }

    pub fn view(&self, speed: u64, eta: Option<u64>) -> View {
        View {
            id: self.id.clone(),
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            kind: self.kind,
            status: self.status,
            steps: self.steps.clone(),
            step: self.step,
            received: self.received,
            total: self.total,
            speed,
            eta,
            error: self.error.clone(),
            added: self.added,
            finished: self.finished,
        }
    }
}

/// What the Downloads tab sees of a job.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: Kind,
    pub status: Status,
    pub steps: Vec<Step>,
    pub step: Step,
    pub received: u64,
    pub total: u64,
    /// Bytes per second right now; 0 when not downloading.
    pub speed: u64,
    /// Seconds left at the current speed.
    pub eta: Option<u64>,
    pub error: Option<String>,
    pub added: i64,
    pub finished: Option<i64>,
}
