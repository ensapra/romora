// App-wide state shared by the tabs: the game list, downloads in flight and installed apps.
import { api, onFinished, onGameStatus, onProgress, type Game, type GameStatus, type Installed } from "./api";

export const lib = $state({
  games: [] as Game[],
  loading: false,
  error: "",
  /** Progress 0..1 by id (`romm:…` games, `app:…` recomps and emulators) while downloading. */
  progress: {} as Record<string, number>,
  apps: [] as Installed[],
  notice: "",
  /** A button shown with one notice (`notice` equal to `for`), e.g. to open the folder a
   * missing BIOS goes in. Any other notice hides it. */
  noticeAction: null as { for: string; label: string; run: () => void } | null,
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

export async function downloadGame(g: Game) {
  lib.progress[g.id] = 0;
  try {
    await api.download(g.id);
  } catch (e) {
    delete lib.progress[g.id];
    lib.notice = `Could not download ${g.name}: ${e}`;
  }
}

/** Download asks first which recomp or emulator to set up with the game. */
export function askDownload(g: Game) {
  lib.picking = g;
}

/** Downloads the game and installs the chosen way to play it, in the background. */
export async function prepareGame(g: Game, option: string | null) {
  lib.picking = null;
  if (!g.downloaded) lib.progress[g.id] = 0;
  if (option && !lib.apps.some((a) => a.id === option)) lib.progress[`app:${option}`] = 0;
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
    const platform = lib.games.find((g) => g.id === s.id)?.platform;
    lib.notice = `Could not play ${name}: ${s.message ?? "unknown error"}`;
    lib.noticeAction =
      s.folder && platform
        ? { for: lib.notice, label: "Open BIOS folder", run: () => void api.openBiosFolder(platform) }
        : null;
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
  lib.progress[`app:${id}`] = 0;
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
  onProgress((p) => {
    lib.progress[p.id] = p.total > 0 ? p.received / p.total : 0;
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
