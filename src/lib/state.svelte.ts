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
  noticeAction: null as NoticeAction | null,
  /** A game waiting for the player to pick how to play it before it downloads. */
  picking: null as Game | null,
  /** The game being prepared or played, and where it is. */
  playing: null as GameStatus | null,
  /** Games being set up to play: the ROM, then the recomp or emulator, then its settings. */
  installs: {} as Record<string, Install>,
});

/** A button shown with one notice. With `password`, the notice asks for a password first
 * and `run` gets it. */
export type NoticeAction = { for: string; label: string; password?: boolean; run: (password?: string) => void | Promise<void> };

export type Install = {
  /** The recomp or emulator downloaded with the game, if it was missing. */
  app: string | null;
  appName: string | null;
  romDone: boolean;
  appDone: boolean;
  /** 0..1 for the green step when it was not seen filling (the program was already installed,
   * or finished downloading while the game still was), so every install shows all three steps. */
  have: number;
  /** 0..1 through the last step, setting the program up. */
  setup: number;
};

/** Where a game's install stands, for the colour fill on its cover. */
export type Stage = { step: 0 | 1 | 2; label: string; red: number; green: number; blue: number; pct: number | null };

export function installStage(id: string): Stage | null {
  const i = lib.installs[id];
  const rom = lib.progress[id];
  if (!i) return rom === undefined ? null : { step: 0, label: "Downloading", red: rom, green: 0, blue: 0, pct: rom };
  const red = i.romDone ? 1 : (rom ?? 0);
  if (!i.romDone) return { step: 0, label: "Downloading game", red, green: 0, blue: 0, pct: red };
  const app = i.app ? lib.progress[`app:${i.app}`] : undefined;
  if (i.appDone && i.have < 1)
    return { step: 1, label: i.appName ? `${i.app ? "Got" : "Using"} ${i.appName}` : "Emulator ready", red, green: i.have, blue: 0, pct: null };
  const green = i.appDone ? 1 : (app ?? 0);
  if (!i.appDone) return { step: 1, label: `Getting ${i.appName ?? "the emulator"}`, red, green, blue: 0, pct: green };
  return { step: 2, label: "Setting up", red, green, blue: i.setup, pct: null };
}

/** Runs the last step once the game and its program are both here, then shows it as ready. */
function advance(id: string) {
  const i = lib.installs[id];
  if (!i || !i.romDone || !i.appDone || i.setup > 0 || (i.have > 0 && i.have < 1)) return;
  const start = performance.now();
  const greenFor = i.have >= 1 ? 0 : 800;
  // Settings are written again before every launch; this step shows it is ready for that.
  const tick = (now: number) => {
    const cur = lib.installs[id];
    if (!cur) return;
    const t = now - start;
    cur.have = greenFor ? Math.min(1, t / greenFor) : 1;
    cur.setup = Math.max(0, Math.min(1, (t - greenFor) / 1100));
    if (cur.setup < 1) requestAnimationFrame(tick);
    else
      setTimeout(() => {
        delete lib.installs[id];
        patch(id, { downloaded: true });
      }, 450);
  };
  requestAnimationFrame(tick);
}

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
export async function prepareGame(g: Game, option: string | null, optionName: string | null = null) {
  lib.picking = null;
  const needApp = !!option && !lib.apps.some((a) => a.id === option);
  if (!g.downloaded) lib.progress[g.id] = 0;
  if (needApp) lib.progress[`app:${option}`] = 0;
  lib.installs[g.id] = {
    app: needApp ? option : null,
    appName: optionName,
    romDone: g.downloaded,
    appDone: !needApp,
    have: 0,
    setup: 0,
  };
  // The green step still plays when the program is already installed, so every install shows all three.
  if (g.downloaded && !needApp) advance(g.id);
  try {
    await api.prepareGame(g.id, option);
  } catch (e) {
    delete lib.progress[g.id];
    delete lib.installs[g.id];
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

/** What the player can do about missing BIOS files: sign in to RomM again when the sign-in
 * is too old to read firmware, else open the folder the files go in. */
function biosAction(s: GameStatus, notice: string, platform: string | undefined): NoticeAction | null {
  const missing = s.missing_bios;
  if (!missing) return null;
  if (missing.sign_in) {
    return {
      for: notice,
      label: "Sign in to RomM again",
      password: true,
      run: async (password) => {
        if (!password) return;
        try {
          await api.rommSignInAgain(password);
        } catch (e) {
          lib.notice = `Could not sign in to RomM: ${e}`;
          lib.noticeAction = null;
          return;
        }
        lib.notice = "";
        lib.noticeAction = null;
        const g = lib.games.find((x) => x.id === s.id);
        if (g) await playGame(g);
      },
    };
  }
  const system = platform ?? missing.system;
  return { for: notice, label: "Open BIOS folder", run: () => void api.openBiosFolder(system) };
}

function onStatus(s: GameStatus) {
  const name = lib.games.find((g) => g.id === s.id)?.name ?? "The game";
  lib.playing = s;
  if (s.stage === "failed") {
    const platform = lib.games.find((g) => g.id === s.id)?.platform;
    lib.notice = `Could not play ${name}: ${s.message ?? "unknown error"}`;
    lib.noticeAction = biosAction(s, lib.notice, platform);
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
    }
    if (f.error || f.cancelled) {
      // A failed or cancelled part stops the whole install it belonged to.
      for (const [id, i] of Object.entries(lib.installs))
        if (id === f.id || (i.app && `app:${i.app}` === f.id)) delete lib.installs[id];
      return;
    }
    if (f.id.startsWith("app:")) {
      loadApps();
      for (const [id, i] of Object.entries(lib.installs))
        if (i.app && `app:${i.app}` === f.id) {
          i.appDone = true;
          // Seen filling only if the game was already done.
          i.have = i.romDone ? 1 : 0;
          advance(id);
        }
    } else if (lib.installs[f.id]) {
      lib.installs[f.id].romDone = true;
      advance(f.id);
    } else {
      patch(f.id, { downloaded: true });
    }
  });
}
