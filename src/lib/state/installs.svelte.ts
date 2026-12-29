// Getting a game ready: downloading it with its port or emulator, setting both up and bringing its
// save, and where that stands for the fill on its cover.
import { api, inApp, openStorePage, type Game } from "$lib/api/api";
import { platform } from "$lib/platform/platform.svelte";
import type { GameState } from "$lib/utils/libraryGroups";
import { catalogItem } from "./catalog.svelte";
import { lib, loadSetups, patchGame, type Reinstall } from "./state.svelte";
import { syncSave } from "./gameSaves.svelte";

/** Where a game's install stands, for the colour fill on its cover. */
export type Stage = {
  step: 0 | 1 | 2;
  label: string;
  red: number;
  green: number;
  blue: number;
  pct: number | null;
  /** Stopped: something the player has to add, such as a BIOS. */
  problem?: boolean;
};

/** Ready: the ROM and an installed way to play, nothing still installing. Setup: the ROM but no
 * way to play yet (or still setting up). Missing: not on this device. */
export function gameState(g: Game): GameState {
  if (!g.downloaded) return "missing";
  const playable = !!lib.setups[g.id]?.installed && (!installStage(g.id) || lib.pullingSave[g.id] !== undefined);
  return playable ? "ready" : "setup";
}

export function installStage(id: string): Stage | null {
  const save = lib.pullingSave[id];
  if (save !== undefined) return { step: 2, label: "Getting your save", red: 1, green: 1, blue: save, pct: save };
  const i = lib.installs[id];
  const rom = lib.progress[id];
  if (!i) return rom === undefined ? queuedApp(id) : { step: 0, label: "Downloading", red: rom, green: 0, blue: 0, pct: rom };
  const red = i.romDone ? 1 : (rom ?? 0);
  if (!i.romDone) return { step: 0, label: "Downloading game", red, green: 0, blue: 0, pct: red };
  const app = i.app ? lib.progress[`app:${i.app}`] : undefined;
  // Green covers getting the port or emulator and setting it up (setup is automatic).
  if (i.problem) return { step: 1, label: "BIOS needed", red, green: i.have, blue: 0, pct: null, problem: true };
  if (i.appDone && i.have < 1)
    return { step: 1, label: i.appName ? `Setting up ${i.appName}` : "Setting up", red, green: i.have, blue: 0, pct: null };
  const green = i.appDone ? 1 : (app ?? 0);
  if (!i.appDone) return { step: 1, label: `Getting ${i.appName ?? "the emulator"}`, red, green, blue: 0, pct: green };
  return { step: 2, label: "Getting your save", red, green, blue: i.setup, pct: i.setup };
}

/**
 * A game whose port or emulator is still downloading, unpacking or installing without an install
 * started on this screen: picked in its info panel and then played, or still in the queue after a
 * restart. Its card stays filling until the program is ready, never full colour before.
 */
function queuedApp(id: string): Stage | null {
  const s = lib.setups[id];
  const app = s && !s.installed ? lib.progress[`app:${s.option}`] : undefined;
  // A game not on this device stays greyed out: getting its ROM is a download of its own.
  if (app === undefined || !lib.games.find((g) => g.id === id)?.downloaded) return null;
  return { step: 1, label: `Getting the ${s.kind === "emulator" ? "emulator" : "port"}`, red: 1, green: app, blue: 0, pct: app };
}

/** The queue entry a game's card pauses and resumes: the game's own, or, while only its port
 * or emulator is still coming, that program's. */
export function cardJob(id: string): string {
  if (lib.installs[id] || lib.progress[id] !== undefined) return id;
  const s = lib.setups[id];
  return s && lib.progress[`app:${s.option}`] !== undefined ? `app:${s.option}` : id;
}

/**
 * Once the game and its program are both here: green finishes while Romora sets the program up
 * (BIOS files, settings; a missing BIOS stops it there and says what is needed), then blue fills
 * while the player's latest save comes down, so a full-colour cover means "ready, progress here".
 */
export function advance(id: string) {
  const i = lib.installs[id];
  if (!i || !i.romDone || !i.appDone || i.started) return;
  i.started = true;
  let setupDone: "pending" | "ok" | "stopped" = "pending";
  let saveDone = false;
  let last = performance.now();
  const finish = () => {
    delete lib.installs[id];
    patchGame(id, { downloaded: true });
    lib.justReady[id] = true;
    setTimeout(() => delete lib.justReady[id], 1500);
  };
  // Each step eases towards 90% while its work runs, then fills the rest once it is done.
  const ease = (v: number, done: boolean, dt: number) =>
    done ? Math.min(1, v + dt / 350 + 0.01) : v + (0.9 - v) * (1 - Math.exp(-dt / 700));
  const tick = (now: number) => {
    const cur = lib.installs[id];
    if (!cur || cur.problem) return;
    const dt = Math.min(64, now - last);
    last = now;
    if (cur.have < 1 || setupDone !== "ok") {
      if (cur.have < 1) cur.have = ease(cur.have, setupDone === "ok", dt);
    } else {
      cur.setup = ease(cur.setup, saveDone, dt);
      if (cur.setup >= 1) return void setTimeout(finish, 450);
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  const g = lib.games.find((x) => x.id === id);
  // Saves come from RomM when the player syncs there; with a local saves folder they are already here.
  const pullSave = () => syncSave(id).finally(() => (saveDone = true));
  api
    .setupGame(id, i.choice)
    .then((missing) => {
      if (!missing) {
        setupDone = "ok";
        return void pullSave();
      }
      setupDone = "stopped";
      const cur = lib.installs[id];
      if (cur) cur.problem = missing;
      // The game itself is here; the BIOS is all that is left.
      patchGame(id, { downloaded: true });
      lib.biosHelp = { gameId: id, game: g?.name ?? "This game", missing };
    })
    .catch((e) => {
      // Setup runs again before every launch, so a failure here is not fatal.
      setupDone = "ok";
      void pullSave();
      lib.notice = `${g?.name ?? "The game"} is downloaded, but setting it up failed: ${e}`;
    });
}

/** Clears a stopped install, e.g. once its BIOS help is closed. */
export function dismissInstall(id: string) {
  delete lib.installs[id];
}

/** Download asks first which recomp or emulator to set up with the game. */
export function askDownload(g: Game) {
  lib.picking = g;
}

/** Downloads the game and installs the chosen way to play it, in the background. */
export async function prepareGame(g: Game, option: string | null, optionName: string | null = null) {
  lib.picking = null;
  const needApp = !!option && !lib.apps.some((a) => a.id === option);
  if (!g.downloaded) lib.progress[g.id] ??= 0;
  if (needApp) lib.progress[`app:${option}`] ??= 0;
  lib.installs[g.id] = {
    app: needApp ? option : null,
    appName: optionName,
    romDone: g.downloaded,
    appDone: !needApp,
    have: 0,
    setup: 0,
    choice: option,
  };
  // The green step still plays when the program is already installed, so every install shows all three.
  if (g.downloaded && !needApp) advance(g.id);
  try {
    const store = await api.prepareGame(g.id, option);
    if (store && option) {
      // The emulator comes from its store page; the game itself still downloads here, and
      // Play sets everything up once the emulator is installed.
      delete lib.progress[`app:${option}`];
      delete lib.installs[g.id];
      sendToStore(optionName ?? "This emulator", store);
    }
    void loadSetups();
  } catch (e) {
    delete lib.progress[g.id];
    delete lib.installs[g.id];
    if (option) delete lib.progress[`app:${option}`];
    lib.notice = `Could not download ${g.name}: ${e}`;
  }
}

/** An app Romora can't download: a short note first, then its store page opens by itself.
 * Back in Romora, the app list refreshes and finds it once it is installed. */
function sendToStore(name: string, url: string) {
  lib.notice = `${name} installs from its store page. Opening it now; come back once it's installed and Romora starts your games with it.`;
  lib.noticeAction = { for: lib.notice, label: "Open store page", run: () => void openStorePage(url) };
  setTimeout(() => void openStorePage(url).catch((e) => (lib.notice = `Could not open the store page for ${name}: ${e}`)), 1500);
}

/** Android: runs `install`, first asking the player to uninstall a copy from elsewhere, which
 * Android won't let Romora replace (ReinstallDialog). Every install of an app goes through it. */
export async function installOver(id: string, name: string, install: () => Promise<void>) {
  // When this can't be told, the install itself says what is wrong.
  if (await api.needsReinstall(id).catch(() => false)) askReinstall({ id, name, install });
  else await install();
}

function askReinstall(r: Reinstall) {
  // Asked for again while its question waits: the last pick counts, in the same place.
  const at = lib.reinstalls.findIndex((x) => x.id === r.id);
  lib.reinstalls.splice(at < 0 ? lib.reinstalls.length : at, at < 0 ? 0 : 1, r);
}

/** Android: the APK of job `app:<id>` is here, but signed with another key than the copy installed
 * now. With save sync off, only the download tells. Once that copy is gone, the job goes on. */
export function askAboutClash(job: string) {
  const id = job.slice("app:".length);
  askReinstall({ id, name: catalogItem(id)?.name ?? id, install: () => api.resumeDownload(job), clash: true });
}

export const installApp = (id: string, name: string) => installOver(id, name, () => startInstall(id, name));

async function startInstall(id: string, name: string) {
  if (inApp && !platform.info.capabilities.managed_app_installation) {
    lib.notice = `Installing ${name} is unavailable on this device.`;
    return;
  }
  lib.progress[`app:${id}`] ??= 0;
  try {
    const store = await api.installApp(id);
    if (store) {
      delete lib.progress[`app:${id}`];
      sendToStore(name, store);
    }
  } catch (e) {
    delete lib.progress[`app:${id}`];
    lib.notice = `Could not install ${name}: ${e}`;
  }
}
