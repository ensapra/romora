// What a download says about itself in the Downloads tab.
import type { DownloadJob, Step } from "$lib/api/api";
import { duration, formatBytes, timeAgo } from "$lib/utils/format";

const STEPS: Record<Step, string> = { download: "Download", verify: "Verify", extract: "Unpack", install: "Install", upload: "Upload" };
const KINDS = { game: "Game", emulator: "Emulator", recomp: "Port", save: "Save" } as const;

/** The game a job is for: a game job's own id, or the game in a save job's `save:<game>/<file>`. */
export const gameIdOf = (j: DownloadJob) => (j.kind === "save" ? j.id.slice(5, j.id.lastIndexOf("/")) : j.id);

/** How far it is, 0 to 1. */
export const progressOf = (j: DownloadJob) => (j.status === "done" ? 1 : j.total > 0 ? Math.min(1, j.received / j.total) : 0);

export const kindLine = (j: DownloadJob) => [KINDS[j.kind], j.subtitle].filter(Boolean).join(" · ");

/** One finished: what happened. Saves say where they went, not how many bytes moved. */
export const outcome = (j: DownloadJob) =>
  j.kind === "save" ? (j.step === "upload" ? "Sent to RomM" : "Brought from RomM") : j.kind === "game" ? "Downloaded" : "Installed";

export function detail(j: DownloadJob): string {
  if (j.status === "done") return [formatBytes(j.total), j.finished ? timeAgo(j.finished) : ""].filter(Boolean).join(" · ");
  if (j.status === "failed") return j.error ?? "Failed";
  if (j.kind === "save") {
    if (j.status === "queued") return j.step === "upload" ? "Waiting to send to RomM" : "Waiting to bring from RomM";
    return j.step === "upload" ? "Sending to RomM…" : "Bringing from RomM…";
  }
  const size = j.total > 0 ? `${formatBytes(j.received)} of ${formatBytes(j.total)}` : formatBytes(j.received);
  if (j.status === "queued") return `Waiting · ${size}`;
  if (j.status === "paused") return `Paused · ${size}`;
  // Several steps (download, then install): say which one, in words.
  const of = j.steps.length > 1 ? ` · step ${j.steps.indexOf(j.step) + 1} of ${j.steps.length}` : "";
  if (j.step !== "download") return `${STEPS[j.step]}ing…${of}`;
  return (j.speed > 0 ? `${size} · ${formatBytes(j.speed)}/s · ${duration(j.eta)} left` : `${size} · starting…`) + of;
}
