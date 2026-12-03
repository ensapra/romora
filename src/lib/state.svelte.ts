// App-wide state shared by the tabs: the game list, the download queue and installed apps.
import {
  api,
  onDownloadsChanged,
  onFinished,
  onGameStatus,
  onProgress,
  type DownloadJob,
  type Game,
  type GameStatus,
  type Installed,
} from "./api";

export const lib = $state({
  games: [] as Game[],
  loading: false,
  error: "",
  /** Progress 0..1 by id (`romm:…` games, `app:…` recomps and emulators) while queued,
   *  downloading or paused. Drives the rings on game tiles and the bars in the Store. */
  progress: {} as Record<string, number>,
  /** The download queue, in order, plus recently finished items. */
  jobs: [] as DownloadJob[],
  apps: [] as Installed[],
  notice: "",
  /** A game waiting for the player to pick how to play it before it downloads. */
  picking: null as Game | null,
  /** The game being prepared or played, and where it is. */
  playing: null as GameStatus | null,
});

export async function loadGames(refresh = false) {
  lib.loading = true;
  lib.error = "";
  try {
    lib.games = await api.listGames(refresh);
  } catch (e) {
    lib.error = String(e);
  } finally {
    lib.loading = false;
  }
}

export async function loadApps() {
  lib.apps = await api.installedApps().catch(() => []);
}

function patch(id: string, change: Partial<Game>) {
  lib.games = lib.games.map((g) => (g.id === id ? { ...g, ...change } : g));
}

const unfinished = (j: DownloadJob) => j.status === "queued" || j.status === "running" || j.status === "paused";

/** The queue entry for a game or app, if it has one. */
export function jobFor(id: string): DownloadJob | undefined {
  return lib.jobs.find((j) => j.id === id);
}

/** Items still to finish (including paused ones). Shown as a count on the Downloads tab. */
export function activeCount(): number {
  return lib.jobs.filter(unfinished).length;
}

function setJobs(jobs: DownloadJob[]) {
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

/** Download asks first which recomp or emulator to set up with the game. */
export function askDownload(g: Game) {
  lib.picking = g;
}

/** Downloads the game and installs the chosen way to play it, in the background. */
export async function prepareGame(g: Game, option: string | null) {
  lib.picking = null;
  if (!g.downloaded) lib.progress[g.id] ??= 0;
  if (option && !lib.apps.some((a) => a.id === option)) lib.progress[`app:${option}`] ??= 0;
  try {
    await api.prepareGame(g.id, option);
  } catch (e) {
    delete lib.progress[g.id];
    if (option) delete lib.progress[`app:${option}`];
    lib.notice = `Could not download ${g.name}: ${e}`;
  }
}

export async function playGame(g: Game) {
  if (lib.playing && !["finished", "failed"].includes(lib.playing.stage)) {
    lib.notice = "A game is already running.";
    return;
  }
  lib.playing = { id: g.id, stage: "preparing", with: null, message: null, minutes: null };
  try {
    await api.playGame(g.id);
  } catch (e) {
    lib.playing = null;
    lib.notice = `Could not play ${g.name}: ${e}`;
  }
}

function onStatus(s: GameStatus) {
  const name = lib.games.find((g) => g.id === s.id)?.name ?? "The game";
  lib.playing = s;
  if (s.stage === "failed") {
    lib.notice = `Could not play ${name}: ${s.message ?? "unknown error"}`;
    lib.playing = null;
  } else if (s.stage === "finished") {
    lib.playing = null;
    if (s.message) lib.notice = s.message;
  } else if (s.stage === "running" && s.message) {
    lib.notice = s.message;
  }
}

export async function removeGame(g: Game) {
  try {
    await api.deleteLocal(g.id);
    patch(g.id, { downloaded: false });
  } catch (e) {
    lib.notice = `Could not remove ${g.name}: ${e}`;
  }
}

export async function installApp(id: string, name: string) {
  lib.progress[`app:${id}`] ??= 0;
  try {
    await api.installApp(id);
  } catch (e) {
    delete lib.progress[`app:${id}`];
    lib.notice = `Could not install ${name}: ${e}`;
  }
}

export async function uninstallApp(id: string) {
  await api.uninstallApp(id).catch((e) => (lib.notice = String(e)));
  await loadApps();
}

let listening = false;

export function listen() {
  if (listening) return;
  listening = true;
  loadDownloads();
  onDownloadsChanged(setJobs);
  onProgress((p) => {
    lib.progress[p.id] = p.total > 0 ? p.received / p.total : 0;
    const j = jobFor(p.id);
    if (j) {
      j.received = p.received;
      j.total = p.total;
      if (p.speed !== undefined) j.speed = p.speed;
      if (p.eta !== undefined) j.eta = p.eta;
      if (p.step) j.step = p.step;
    }
  });
  onGameStatus(onStatus);
  api.runningGame().then((id) => {
    if (id && !lib.playing) lib.playing = { id, stage: "running", with: null, message: null, minutes: null };
  }).catch(() => {});
  onFinished((f) => {
    delete lib.progress[f.id];
    if (f.error) {
      lib.notice = `Download failed: ${f.error}`;
    } else if (!f.cancelled) {
      if (f.id.startsWith("app:")) loadApps();
      else patch(f.id, { downloaded: true });
    }
  });
}
