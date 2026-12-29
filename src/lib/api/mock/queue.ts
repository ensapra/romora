// A pretend download queue for the web preview: same commands and events as the Rust
// manager (two at a time, steps, pause, resume, cancel), driven by a timer.
import type { DownloadJob, Step } from "../api";

type Emit = (event: string, payload: unknown) => void;
type Item = DownloadJob & { rate: number };

/** Two at a time, or as many as Settings › Downloads would allow (`romora-preview-downloads`). */
const MAX_ACTIVE = (() => {
  try {
    return Number(localStorage.getItem("romora-preview-downloads")) || 2;
  } catch {
    return 2;
  }
})();
const TICK = 250;
/** UI tests can make pretend downloads faster (`romora-preview-speed` in localStorage). */
const SPEED = (() => {
  try {
    return Number(localStorage.getItem("romora-preview-speed")) || 1;
  } catch {
    return 1;
  }
})();

/** `clash`: why a finished download can't be installed over the copy there is (Android), if so. */
export function createQueue(emit: Emit, onDone: (id: string) => void, clash: (id: string) => string | null = () => null) {
  const now = () => Math.floor(Date.now() / 1000);
  const jobs: Item[] = [];
  let timer: number | undefined;

  const view = (): DownloadJob[] => jobs.map(({ rate: _rate, ...j }) => ({ ...j }));
  const changed = () => emit("downloads-changed", view());

  function pump() {
    let running = jobs.filter((j) => j.status === "running").length;
    for (const j of jobs) {
      if (running >= MAX_ACTIVE) break;
      if (j.status === "queued") {
        j.status = "running";
        j.step = j.steps[0];
        running++;
      }
    }
    if (!timer && running) timer = window.setInterval(tick, TICK);
    changed();
  }

  function tick() {
    let anyChange = false;
    for (const j of jobs.filter((x) => x.status === "running")) {
      if (j.step === "download" || j.step === "upload") {
        // Speeds wobble a little, like a real connection.
        j.speed = Math.round(j.rate * SPEED * (0.8 + Math.random() * 0.4));
        j.received = Math.min(j.total, j.received + (j.speed * TICK) / 1000);
        j.eta = j.speed ? Math.ceil((j.total - j.received) / j.speed) : null;
        emit("download-progress", { id: j.id, received: j.received, total: j.total, speed: j.speed, eta: j.eta, step: j.step });
        if (j.received < j.total) continue;
      }
      const next = j.steps[j.steps.indexOf(j.step) + 1] as Step | undefined;
      anyChange = true;
      j.speed = 0;
      j.eta = null;
      const refused = next ? null : clash(j.id);
      if (next) {
        j.step = next;
      } else if (refused) {
        j.status = "failed";
        j.error = refused;
        emit("download-finished", { id: j.id, error: refused, cancelled: false, clash: true });
      } else {
        j.status = "done";
        j.finished = now();
        onDone(j.id);
        emit("download-finished", { id: j.id, error: null, cancelled: false });
      }
    }
    if (!jobs.some((j) => j.status === "running")) {
      clearInterval(timer);
      timer = undefined;
    }
    if (anyChange) pump();
  }

  function find(id: string) {
    return jobs.find((j) => j.id === id);
  }

  return {
    list: view,
    add(job: Omit<DownloadJob, "status" | "step" | "received" | "speed" | "eta" | "error" | "added" | "finished">, rate: number) {
      const existing = find(job.id);
      if (existing && existing.status !== "done") {
        if (existing.status === "paused" || existing.status === "failed") existing.status = "queued";
        return pump();
      }
      if (existing) jobs.splice(jobs.indexOf(existing), 1);
      jobs.push({ ...job, status: "queued", step: job.steps[0], received: 0, speed: 0, eta: null, error: null, added: now(), finished: null, rate });
      pump();
    },
    /** Starts the preview with a game paused half way, as if Romora was closed mid download. */
    seed(job: DownloadJob) {
      jobs.push({ ...job, rate: 6_000_000 });
    },
    pause(id: string) {
      const j = find(id);
      if (j && (j.status === "running" || j.status === "queued")) {
        j.status = "paused";
        j.speed = 0;
        j.eta = null;
        pump();
      }
    },
    resume(id: string) {
      const j = find(id);
      if (j && (j.status === "paused" || j.status === "failed")) {
        j.status = "queued";
        j.error = null;
        pump();
      }
    },
    pauseAll() {
      jobs.filter((j) => j.status === "running" || j.status === "queued").forEach((j) => this.pause(j.id));
    },
    resumeAll() {
      jobs.filter((j) => j.status === "paused" || j.status === "failed").forEach((j) => this.resume(j.id));
    },
    cancel(id: string) {
      const j = find(id);
      if (!j) return;
      jobs.splice(jobs.indexOf(j), 1);
      if (j.status !== "done") emit("download-finished", { id, error: null, cancelled: true });
      pump();
    },
    clearFinished() {
      for (let i = jobs.length - 1; i >= 0; i--) if (jobs[i].status === "done") jobs.splice(i, 1);
      changed();
    },
  };
}
