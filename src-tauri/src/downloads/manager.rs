//! The download manager: one queue for games, recomps and emulators. Runs a few jobs at once,
//! walks each through its steps, saves the queue so it survives a restart, and tells the UI.
//!
//! Events:
//! - `downloads-changed`: every job (`View[]`) whenever one is added, changes status or step.
//! - `download-progress`: `{ id, received, total, speed, eta, step }`, a few times a second.
//! - `download-finished`: `{ id, error, cancelled, clash }` once a job is done, failed or cancelled.

use crate::locks::MutexExt;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::oneshot;

use super::error::Error;
use super::fetch::{self, Observer};
use super::job::{Job, Status, Step, View};
use super::queue::{self, Store};
use super::recipe::{Spec, StepReporter};
use super::speed::{self, Meter};
use super::stop::{Reason, Stop};
use super::verify;
use crate::library::Library;

const EMIT_EVERY: Duration = Duration::from_millis(250);
const SAVE_EVERY: Duration = Duration::from_secs(5);

#[derive(Clone, Serialize)]
struct Progress<'a> {
    id: &'a str,
    received: u64,
    total: u64,
    speed: u64,
    eta: Option<u64>,
    step: Step,
}

#[derive(Clone, Serialize)]
struct Finished<'a> {
    id: &'a str,
    /// Null on success.
    error: Option<String>,
    cancelled: bool,
    /// Android: a copy signed with another key is in the way (`Error::Clash`), and the UI asks
    /// whether to uninstall it. Not when Play waits for the job: that says itself what happened.
    clash: bool,
}

struct Live {
    stop: Arc<Stop>,
    meter: Meter,
    last_emit: Instant,
    last_save: Instant,
}

type Waiter = oneshot::Sender<Result<(), String>>;

#[derive(Default)]
struct Inner {
    jobs: Vec<Job>,
    live: HashMap<String, Live>,
    waiters: HashMap<String, Vec<Waiter>>,
}

pub struct Downloads {
    app: AppHandle,
    store: Store,
    inner: Mutex<Inner>,
}

impl Downloads {
    pub fn new(app: &AppHandle) -> Self {
        let dir = app.path().app_data_dir().expect("data dir");
        let store = Store::new(&dir);
        let mut jobs = store.load();
        queue::restore(&mut jobs);
        Downloads { app: app.clone(), store, inner: Mutex::new(Inner { jobs, ..Default::default() }) }
    }

    /// A panic in one job must not lock everyone else out.
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.locked()
    }

    pub fn list(&self) -> Vec<View> {
        views(&self.lock())
    }

    pub fn find(&self, id: &str) -> Option<View> {
        self.lock().jobs.iter().find(|j| j.id == id).map(|j| j.view(0, None))
    }

    /// True while any job is actively running (not queued or paused).
    pub fn any_running(&self) -> bool {
        !self.lock().live.is_empty()
    }

    /// Adds a job, or wakes up the existing one with the same id. One left over from another
    /// release starts anew: it would install that release, not the one asked for.
    pub fn enqueue(&self, job: Job) {
        {
            let mut inner = self.lock();
            match inner.jobs.iter_mut().find(|j| j.id == job.id) {
                Some(j) if matches!(j.status, Status::Queued | Status::Running) => return,
                Some(j) if matches!(j.status, Status::Paused | Status::Failed) && j.spec.same_file(&job.spec) => {
                    j.status = Status::Queued;
                    j.error = None;
                }
                Some(j) => *j = job,
                None => inner.jobs.push(job),
            }
            self.changed(&inner);
        }
        self.pump();
    }

    /// Play waits for this job: if it is still queued, it starts now.
    pub fn hurry(&self, id: &str) {
        if let Some(j) = self.lock().jobs.iter_mut().find(|j| j.id == id && j.status == Status::Queued) {
            j.awaited = true;
        }
        self.pump();
    }

    pub fn pause(&self, id: &str) {
        let mut inner = self.lock();
        if let Some(live) = inner.live.get(id) {
            live.stop.request(Reason::Pause);
        } else if let Some(j) = inner.jobs.iter_mut().find(|j| j.id == id && j.status == Status::Queued) {
            j.status = Status::Paused;
            self.changed(&inner);
        }
    }

    pub fn resume(&self, id: &str) {
        {
            let mut inner = self.lock();
            let Some(j) = inner.jobs.iter_mut().find(|j| j.id == id) else { return };
            if !matches!(j.status, Status::Paused | Status::Failed) {
                return;
            }
            if let Spec::Save { game_id } = &j.spec {
                retry_save(&self.app, game_id.clone());
                return;
            }
            j.status = Status::Queued;
            j.error = None;
            self.changed(&inner);
        }
        self.pump();
    }

    /// Pauses everything that is queued or running.
    pub fn pause_all(&self) {
        let ids: Vec<String> =
            self.lock().jobs.iter().filter(|j| matches!(j.status, Status::Queued | Status::Running)).map(|j| j.id.clone()).collect();
        for id in ids {
            self.pause(&id);
        }
    }

    /// Resumes everything that is paused or failed, in queue order.
    pub fn resume_all(&self) {
        {
            let mut inner = self.lock();
            let mut saves = std::collections::BTreeSet::new();
            for j in inner.jobs.iter_mut().filter(|j| matches!(j.status, Status::Paused | Status::Failed)) {
                if let Spec::Save { game_id } = &j.spec {
                    saves.insert(game_id.clone());
                    continue;
                }
                j.status = Status::Queued;
                j.error = None;
            }
            for game_id in saves {
                retry_save(&self.app, game_id);
            }
            self.changed(&inner);
        }
        self.pump();
    }

    /// Stops a job and deletes what it downloaded. A finished job just leaves the list.
    pub fn cancel(&self, id: &str) {
        let spec = {
            let mut inner = self.lock();
            if let Some(live) = inner.live.get(id) {
                live.stop.request(Reason::Cancel);
                return;
            }
            let Some(pos) = inner.jobs.iter().position(|j| j.id == id) else { return };
            let job = inner.jobs.remove(pos);
            let waiters = inner.waiters.remove(id).unwrap_or_default();
            self.changed(&inner);
            for w in waiters {
                let _ = w.send(Err("Download cancelled".into()));
            }
            if job.status == Status::Done {
                return;
            }
            job.spec
        };
        let _ = self.app.emit("download-finished", Finished { id, error: None, cancelled: true, clash: false });
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move { spec.discard(&app).await });
    }

    /// Removes finished jobs from the list.
    pub fn clear_finished(&self) {
        let mut inner = self.lock();
        inner.jobs.retain(|j| j.status != Status::Done);
        self.changed(&inner);
    }

    /// Resolves when job `id` finishes: `Ok` once installed, `Err` if it fails or is cancelled.
    /// A paused job keeps the caller waiting until it is resumed and done.
    pub async fn wait(&self, id: &str) -> Result<(), String> {
        let rx = {
            let mut inner = self.lock();
            let Some(job) = inner.jobs.iter().find(|j| j.id == id) else {
                return Err(format!("{id} is not downloading"));
            };
            match job.status {
                Status::Done => return Ok(()),
                Status::Failed => return Err(job.error.clone().unwrap_or_else(|| "Download failed".into())),
                _ => {}
            }
            let (tx, rx) = oneshot::channel();
            inner.waiters.entry(id.to_string()).or_default().push(tx);
            rx
        };
        rx.await.unwrap_or_else(|_| Err("Download stopped".into()))
    }

    /// Starts queued jobs while there is room. Holds off while a storage folder is moving;
    /// the move calls this again when it is done.
    pub fn pump(&self) {
        let mut inner = self.lock();
        // Checked under the lock, after the mover claimed `moving`: the mover then checks
        // `any_running` under the same lock, so one of the two always sees the other.
        if self.app.state::<Library>().moving.load(Ordering::SeqCst) {
            return;
        }
        // As many at once as Settings › Downloads allows; the rest wait their turn.
        let start = queue::next_to_start(&inner.jobs, self.app.state::<Library>().settings().max_downloads());
        if start.is_empty() {
            return;
        }
        for id in start {
            let Some(j) = inner.jobs.iter_mut().find(|j| j.id == id) else { continue };
            j.status = Status::Running;
            j.awaited = false;
            j.error = None;
            j.step = j.steps.first().copied().unwrap_or(Step::Download);
            let spec = j.spec.clone();
            let stop = Arc::new(Stop::new());
            let now = Instant::now();
            inner.live.insert(
                id.clone(),
                Live { stop: stop.clone(), meter: Meter::default(), last_emit: now, last_save: now },
            );
            let app = self.app.clone();
            tauri::async_runtime::spawn(async move {
                let dl = app.state::<Downloads>();
                let result = dl.execute(&id, &spec, &stop).await;
                dl.finish(&id, &spec, result).await;
            });
        }
        self.changed(&inner);
    }

    async fn execute(&self, id: &str, spec: &Spec, stop: &Stop) -> Result<(), Error> {
        let src = spec.source(&self.app).await?;
        let validator = self.update(id, |j| {
            j.steps = src.steps.clone();
            j.step = Step::Download;
            if let Some(v) = &src.version {
                j.subtitle = v.clone();
            }
            if j.total == 0 {
                j.total = src.size_hint;
            }
            j.validator.clone()
        });
        let mut observer = Reporter { dl: self, id };
        fetch::fetch(&crate::http::client(), &src.request, &src.part, validator.flatten().as_deref(), stop, &mut observer)
            .await?;

        if let Some(digest) = src.digest.clone() {
            observer.step(Step::Verify);
            let part = src.part.clone();
            let ok = tauri::async_runtime::spawn_blocking(move || verify::matches(&part, &digest))
                .await
                .map_err(|e| Error::Source(e.to_string()))??;
            if !ok {
                let _ = tokio::fs::remove_file(&src.part).await;
                return Err(Error::Checksum);
            }
        }
        // Last chance to stop; unpacking and moving into place run to the end.
        if stop.reason().is_some() {
            return Err(Error::Stopped);
        }
        spec.install(&self.app, &src, &observer).await
    }

    async fn finish(&self, id: &str, spec: &Spec, result: Result<(), Error>) {
        let reason = self.lock().live.get(id).and_then(|l| l.stop.reason());
        let cancelled = result.is_err() && reason == Some(Reason::Cancel);
        if cancelled {
            spec.discard(&self.app).await;
        }
        let clash = matches!(result, Err(Error::Clash(_)));
        let (event, waiters) = {
            let mut inner = self.lock();
            inner.live.remove(id);
            let outcome: Option<Result<(), String>> = match result {
                _ if cancelled => {
                    inner.jobs.retain(|j| j.id != id);
                    Some(Err("Download cancelled".into()))
                }
                Ok(()) => {
                    if let Some(j) = inner.jobs.iter_mut().find(|j| j.id == id) {
                        j.status = Status::Done;
                        j.finished = Some(crate::romm::now());
                        j.total = j.total.max(j.received);
                        j.received = j.total;
                        j.error = None;
                    }
                    queue::trim_history(&mut inner.jobs);
                    Some(Ok(()))
                }
                Err(Error::Stopped) => {
                    if let Some(j) = inner.jobs.iter_mut().find(|j| j.id == id) {
                        j.status = Status::Paused;
                    }
                    None
                }
                Err(e) => {
                    if let Some(j) = inner.jobs.iter_mut().find(|j| j.id == id) {
                        j.status = Status::Failed;
                        j.error = Some(e.to_string());
                    }
                    Some(Err(e.to_string()))
                }
            };
            self.changed(&inner);
            let waiters = if outcome.is_some() { inner.waiters.remove(id).unwrap_or_default() } else { Vec::new() };
            (outcome, waiters)
        };
        if let Some(outcome) = event {
            let error = outcome.as_ref().err().filter(|_| !cancelled).cloned();
            let _ = self.app.emit("download-finished", Finished { id, error, cancelled, clash: clash && !cancelled && waiters.is_empty() });
            for w in waiters {
                let _ = w.send(outcome.clone());
            }
        }
        self.pump();
    }

    /// Changes one job under the lock and returns what `f` returns.
    fn update<R>(&self, id: &str, f: impl FnOnce(&mut Job) -> R) -> Option<R> {
        let mut inner = self.lock();
        let r = inner.jobs.iter_mut().find(|j| j.id == id).map(f);
        self.changed(&inner);
        r
    }

    /// A save sync started sending (`Step::Upload`) or bringing (`Step::Download`) a save:
    /// it shows in Downloads as job `save:<game id>/<file>`.
    pub fn save_started(&self, game_id: &str, game: &str, file: &str, step: Step, size: u64) {
        let id = format!("save:{game_id}/{file}");
        let mut inner = self.lock();
        let job = Job {
            title: game.to_string(),
            subtitle: file.to_string(),
            status: Status::Running,
            steps: vec![step],
            step,
            total: size,
            ..Job::new(id.clone(), super::job::Kind::Save, Spec::Save { game_id: game_id.to_string() }, crate::romm::now())
        };
        inner.jobs.retain(|j| j.id != id);
        inner.jobs.push(job);
        self.changed(&inner);
    }

    /// The save transfer `save_started` reported ended; a failed one keeps its error and Retry.
    pub fn save_finished(&self, game_id: &str, file: &str, result: &Result<(), String>) {
        let id = format!("save:{game_id}/{file}");
        self.update(&id, |j| {
            j.finished = Some(crate::romm::now());
            match result {
                Ok(()) => {
                    j.status = Status::Done;
                    j.received = j.total;
                }
                Err(e) => {
                    j.status = Status::Failed;
                    j.error = Some(e.clone());
                }
            }
        });
    }

    /// Saves the queue and sends the whole list to the UI. Save transfers aren't kept: the
    /// next sync redoes whatever didn't finish.
    fn changed(&self, inner: &Inner) {
        let kept: Vec<Job> = inner.jobs.iter().filter(|j| !matches!(j.spec, Spec::Save { .. })).cloned().collect();
        if let Err(e) = self.store.save(&kept) {
            eprintln!("Could not save the download queue: {e}");
        }
        let _ = self.app.emit("downloads-changed", views(inner));
    }
}

/// Retry on a failed save: syncs that game's saves again, which reports each transfer anew.
fn retry_save(app: &AppHandle, game_id: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = crate::saves::sync_game(&app.state::<Library>(), &game_id).await {
            log::warn!("Retrying the saves of {game_id}: {e}");
        }
    });
}

fn views(inner: &Inner) -> Vec<View> {
    inner
        .jobs
        .iter()
        .map(|j| {
            let speed = inner.live.get(&j.id).filter(|_| j.step == Step::Download).map(|l| l.meter.rate()).unwrap_or(0);
            j.view(speed, speed::eta(j.total.saturating_sub(j.received), speed))
        })
        .collect()
}

/// Feeds a running job's progress back into the manager.
struct Reporter<'a> {
    dl: &'a Downloads,
    id: &'a str,
}

impl Observer for Reporter<'_> {
    fn started(&mut self, validator: Option<String>, total: Option<u64>) {
        self.dl.update(self.id, |j| {
            j.validator = validator;
            if let Some(t) = total {
                j.total = t;
            }
        });
    }

    fn progress(&mut self, received: u64, total: Option<u64>) {
        let mut inner = self.dl.lock();
        let Inner { jobs, live, .. } = &mut *inner;
        let (Some(job), Some(live)) = (jobs.iter_mut().find(|j| j.id == self.id), live.get_mut(self.id)) else { return };
        job.received = received;
        if let Some(t) = total {
            job.total = t;
        }
        let now = Instant::now();
        live.meter.add(now, received);
        if now.duration_since(live.last_emit) < EMIT_EVERY && Some(received) != total {
            return;
        }
        live.last_emit = now;
        let speed = live.meter.rate();
        let _ = self.dl.app.emit(
            "download-progress",
            Progress {
                id: self.id,
                received,
                total: job.total,
                speed,
                eta: speed::eta(job.total.saturating_sub(received), speed),
                step: job.step,
            },
        );
        if now.duration_since(live.last_save) >= SAVE_EVERY {
            live.last_save = now;
            if let Err(e) = self.dl.store.save(jobs) {
                eprintln!("Could not save the download queue: {e}");
            }
        }
    }
}

impl StepReporter for Reporter<'_> {
    fn step(&self, step: Step) {
        self.dl.update(self.id, |j| j.step = step);
    }
}
