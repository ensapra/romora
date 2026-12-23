// The download queue as the core reports it.
import { api, type DownloadJob } from "$lib/api/api";
import { lib, loadSetups } from "./state.svelte";

const unfinished = (j: DownloadJob) => j.status === "queued" || j.status === "running" || j.status === "paused";

/** The queue entry for a game or app, if it has one. */
export function jobFor(id: string): DownloadJob | undefined {
  return lib.jobs.find((j) => j.id === id);
}

/** Items still to finish (including paused ones). Shown as a count on the Downloads tab. */
export function activeCount(): number {
  return lib.jobs.filter(unfinished).length;
}

export function setJobs(jobs: DownloadJob[]) {
  // A port or emulator newly in the queue may be for a game picked elsewhere (its info panel,
  // or Play choosing one), so learn which game it is for and fill that game's card.
  const known = new Set(lib.jobs.map((j) => j.id));
  if (jobs.some((j) => j.id.startsWith("app:") && unfinished(j) && !known.has(j.id))) void loadSetups();
  lib.jobs = jobs;
  const progress: Record<string, number> = {};
  for (const j of jobs) if (unfinished(j)) progress[j.id] = j.total > 0 ? j.received / j.total : 0;
  lib.progress = progress;
}

export async function loadDownloads() {
  setJobs(await api.listDownloads().catch(() => []));
}

export const pauseDownload = (id: string) => api.pauseDownload(id).catch((e) => (lib.notice = String(e)));
export const resumeDownload = (id: string) => api.resumeDownload(id).catch((e) => (lib.notice = String(e)));
export const cancelDownload = (id: string) => api.cancelDownload(id).catch((e) => (lib.notice = String(e)));

/** Tile click while a download is in the queue: pause it, or carry on if it was paused. */
export function toggleDownload(id: string) {
  const j = jobFor(id);
  if (j && (j.status === "paused" || j.status === "failed")) return resumeDownload(id);
  return pauseDownload(id);
}
