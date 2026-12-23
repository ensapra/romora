//! The ordered list of jobs: which ones start next, what survives a restart, and saving it.

use std::path::{Path, PathBuf};

use super::job::{Job, Status};

/// Finished jobs kept in the list so the Downloads tab can show what just completed.
const HISTORY: usize = 30;

/// Ids of queued jobs to start now, oldest first, so that at most `max` run at once. One that
/// Play waits for starts whatever else is running: big games must not hold it up.
pub fn next_to_start(jobs: &[Job], max: usize) -> Vec<String> {
    let running = jobs.iter().filter(|j| j.status == Status::Running).count();
    let queued = |awaited: bool| jobs.iter().filter(move |j| j.status == Status::Queued && j.awaited == awaited);
    let room = max.saturating_sub(running + queued(true).count());
    queued(true).chain(queued(false).take(room)).map(|j| j.id.clone()).collect()
}

/// After a restart nothing is running: jobs that were go back to the queue, keeping their
/// order, and old history is trimmed.
pub fn restore(jobs: &mut Vec<Job>) {
    for j in jobs.iter_mut() {
        if j.status == Status::Running {
            j.status = Status::Queued;
        }
    }
    trim_history(jobs);
}

/// Keeps only the newest `HISTORY` finished jobs.
pub fn trim_history(jobs: &mut Vec<Job>) {
    let mut done: Vec<(i64, String)> =
        jobs.iter().filter(|j| j.status == Status::Done).map(|j| (j.finished.unwrap_or(0), j.id.clone())).collect();
    if done.len() <= HISTORY {
        return;
    }
    done.sort();
    let drop: Vec<String> = done[..done.len() - HISTORY].iter().map(|(_, id)| id.clone()).collect();
    jobs.retain(|j| !drop.contains(&j.id));
}

/// `downloads.json` in the app data folder, written atomically.
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(dir: &Path) -> Self {
        Store { path: dir.join("downloads.json") }
    }

    pub fn load(&self) -> Vec<Job> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, jobs: &[Job]) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(jobs).map_err(std::io::Error::other)?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads::job::Kind;
    use crate::downloads::recipe::Spec;

    fn job(id: &str, status: Status) -> Job {
        let mut j = Job::new(id.into(), Kind::Emulator, Spec::App { id: id.into(), version: None }, 0);
        j.status = status;
        j
    }

    #[test]
    fn starts_oldest_queued_up_to_limit() {
        let jobs = vec![
            job("a", Status::Running),
            job("b", Status::Paused),
            job("c", Status::Queued),
            job("d", Status::Queued),
            job("e", Status::Queued),
        ];
        assert_eq!(next_to_start(&jobs, 2), vec!["c"]);
        assert_eq!(next_to_start(&jobs, 3), vec!["c", "d"]);
        assert!(next_to_start(&jobs, 1).is_empty());
    }

    #[test]
    fn what_play_waits_for_never_waits_for_a_big_game() {
        let mut jobs = vec![job("rom", Status::Running), job("rom2", Status::Queued), job("update", Status::Queued)];
        jobs[2].awaited = true;
        assert_eq!(next_to_start(&jobs, 1), vec!["update"]);
        assert_eq!(next_to_start(&jobs, 2), vec!["update"]);
        assert_eq!(next_to_start(&jobs, 3), vec!["update", "rom2"]);
    }

    #[test]
    fn restart_requeues_running_and_keeps_paused() {
        let mut jobs = vec![job("a", Status::Running), job("b", Status::Paused), job("c", Status::Failed)];
        restore(&mut jobs);
        let s: Vec<_> = jobs.iter().map(|j| j.status).collect();
        assert_eq!(s, vec![Status::Queued, Status::Paused, Status::Failed]);
    }

    #[test]
    fn trims_oldest_history() {
        let mut jobs: Vec<Job> = (0..40)
            .map(|i| {
                let mut j = job(&format!("j{i}"), Status::Done);
                j.finished = Some(i);
                j
            })
            .collect();
        jobs.push(job("live", Status::Queued));
        trim_history(&mut jobs);
        assert_eq!(jobs.len(), HISTORY + 1);
        assert!(jobs.iter().any(|j| j.id == "live"));
        assert!(!jobs.iter().any(|j| j.id == "j0"));
        assert!(jobs.iter().any(|j| j.id == "j39"));
    }

    #[test]
    fn store_round_trips() {
        let dir = std::env::temp_dir().join(format!("romora-queue-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let store = Store::new(&dir);
        assert!(store.load().is_empty());
        let mut j = job("app:ares", Status::Paused);
        j.validator = Some("\"abc\"".into());
        j.received = 42;
        store.save(&[j]).unwrap();
        let back = store.load();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].status, Status::Paused);
        assert_eq!(back[0].validator.as_deref(), Some("\"abc\""));
        assert_eq!(back[0].received, 42);
        std::fs::remove_dir_all(dir).ok();
    }
}
