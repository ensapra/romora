// App-wide state shared by the tabs: the game list, downloads in flight and installed apps.
import { api, onFinished, onProgress, type Game, type Installed } from "./api";

export const lib = $state({
  games: [] as Game[],
  loading: false,
  error: "",
  /** Progress 0..1 by id (`romm:…` games, `app:…` recomps and emulators) while downloading. */
  progress: {} as Record<string, number>,
  apps: [] as Installed[],
  notice: "",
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
