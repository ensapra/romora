// App-wide state shared by the tabs: the game list, the download queue and installed apps.
import {
  api,
  inApp,
  onDownloadsChanged,
  onFinished,
  onGamesChanged,
  onGameStatus,
  onProgress,
  onSavesSynced,
  onSaveQuestion,
  openStorePage,
  type DownloadJob,
  type SyncReport,
  type SaveConflict,
  type Game,
  type GameSetup,
  type GameStatus,
  type Installed,
  type MissingBios,
  type SaveChoice,
  type SaveConversionPlan,
  type SaveQuestion,
} from "$lib/api/api";
import type { SaveAnswer } from "$lib/features/play/SaveQuestionDialog.svelte";
import { family } from "./gamepad.svelte";
import { platform } from "$lib/platform/platform.svelte";
import { revealMainWindow } from "$lib/platform/windowControls";
import type { GameState } from "$lib/utils/libraryGroups";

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
  /** Android: icons read from downloaded APKs not installed yet, by catalog id. */
  apkIcons: {} as Record<string, string>,
  /** Recomps and emulators being removed, so their button shows it and can't be pressed twice. */
  removing: {} as Record<string, boolean>,
  notice: "",
  /** A button shown with one notice (`notice` equal to `for`), e.g. to open the folder a
   * missing BIOS goes in. Any other notice hides it. */
  noticeAction: null as { for: string; label: string; run: () => void } | null,
  /** Android returned to the app; open this game's save controls on request. */
  savesGameToSync: null as string | null,
  /** Games whose saves are not in sync (a conflict, an error, or a sync Romora could not run),
   * by game id, with what went wrong. Their covers lose the blue channel until it is fixed. */
  saveIssues: {} as Record<string, string>,
  /** Saves changed on this device and on RomM with "You choose" on: the game's info asks which to keep. */
  saveConflicts: [] as SaveConflict[],
  /** Games that just finished installing, for a moment: their cards pop into "ready". */
  justReady: {} as Record<string, boolean>,
  /** Play on a game whose latest save is not here: blue fills while it comes down, then it starts. */
  pullingSave: {} as Record<string, number>,
  /** A game waiting for the player to pick how to play it before it downloads. */
  picking: null as Game | null,
  /** Android: a copy from elsewhere to uninstall before `install` can run (ReinstallDialog). */
  reinstall: null as { id: string; name: string; install: () => Promise<void> } | null,
  /** The game being prepared or played, and where it is. */
  playing: null as GameStatus | null,
  /** BIOS files a game needs before it can be played, shown in a dialog. */
  biosHelp: null as { gameId: string; game: string; missing: MissingBios } | null,
  /** Asked before Play: the game's save has to be converted for the emulator starting. */
  /** A game's saves need the player's decision (SaveQuestionDialog). */
  saveQuestion: null as { game: string; question: SaveQuestion; answer: (a: SaveAnswer | null) => void } | null,
  saveConvert: null as { game: string; plan: SaveConversionPlan; answer: (choice: SaveChoice | null, remember: boolean) => void } | null,
  /** Games being set up to play: the ROM, then the recomp or emulator, then its settings. */
  installs: {} as Record<string, Install>,
  /** Each game's picked way to play, by game id: what the "Port" or "Emu" tag on its card shows. */
  setups: {} as Record<string, GameSetup>,
  setupsLoading: false,
  /** Settings › Library › "Allow deleting local files": off, removing a game never deletes its
   * file (or saves), only its port or emulator. The core enforces it; this shapes the buttons. */
  allowDeleteLocal: false,
});

export type Install = {
  /** The recomp or emulator downloaded with the game, if it was missing. */
  app: string | null;
  appName: string | null;
  romDone: boolean;
  appDone: boolean;
  /** 0..1 for the green step when it was not seen filling (the program was already installed,
   * or finished downloading while the game still was), so every install shows all three steps. */
  have: number;
  /** 0..1 through the last (blue) step: bringing the player's latest save to this device. */
  setup: number;
  /** The way to play chosen for this game. */
  choice: string | null;
  started?: boolean;
  /** Set when setup stopped for a missing BIOS. */
  problem?: MissingBios | null;
};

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
function advance(id: string) {
  const i = lib.installs[id];
  if (!i || !i.romDone || !i.appDone || i.started) return;
  i.started = true;
  let setupDone: "pending" | "ok" | "stopped" = "pending";
  let saveDone = false;
  let last = performance.now();
  const finish = () => {
    delete lib.installs[id];
    patch(id, { downloaded: true });
    lib.justReady[id] = true;
    setTimeout(() => delete lib.justReady[id], 1000);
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
      patch(id, { downloaded: true });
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

export async function loadGames(refresh = false) {
  lib.loading = true;
  lib.error = "";
  try {
    // The default follows RomM, which the sources just loaded may have changed.
    [lib.games, lib.allowDeleteLocal] = await Promise.all([api.listGames(refresh), api.allowDeleteLocal().catch(() => false)]);
  } catch (e) {
    lib.error = String(e);
  } finally {
    lib.loading = false;
  }
}

/** Installed apps, and with them which games are set up to play with what. */
export async function loadApps() {
  const [apps, apkIcons] = await Promise.all([api.installedApps().catch(() => []), api.downloadedAppIcons().catch(() => ({})), loadSetups()]);
  lib.apps = apps;
  lib.apkIcons = apkIcons;
}

/** Re-reads each game's way to play, e.g. after one is picked. */
export async function loadSetups() {
  lib.setupsLoading = true;
  try {
    lib.setups = await api.gameSetups().catch(() => lib.setups);
  } finally {
    lib.setupsLoading = false;
  }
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

/** Fills the cover's blue while `work` (the save check before Play) runs; resolves with its
 * result once the blue is full. */
function pullSaveThenPlay<T>(id: string, work: Promise<T>): Promise<T> {
  lib.pullingSave[id] = 0;
  let done = false;
  let last = performance.now();
  const synced = work.finally(() => (done = true));
  // A hidden window draws no frames (a shortcut's game starts with Romora hidden): just wait.
  if (document.hidden) return synced.finally(() => void delete lib.pullingSave[id]);
  return new Promise((resolve) => {
    const tick = (now: number) => {
      const dt = Math.min(64, now - last);
      last = now;
      const v = lib.pullingSave[id] ?? 0;
      const next = done ? Math.min(1, v + dt / 350 + 0.01) : v + (0.9 - v) * (1 - Math.exp(-dt / 700));
      lib.pullingSave[id] = next;
      if (next >= 1) {
        setTimeout(() => {
          delete lib.pullingSave[id];
          resolve(synced);
        }, 300);
        return;
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
}

/** Questions about saves come one at a time, whoever asks. */
let asking: Promise<unknown> = Promise.resolve();

function askSaves(game: string, question: SaveQuestion): Promise<SaveAnswer | null> {
  const turn = asking.then(
    () =>
      new Promise<SaveAnswer | null>((resolve) => {
        revealMainWindow(); // the question needs Romora's window
        lib.saveQuestion = {
          game,
          question,
          answer: (a) => {
            lib.saveQuestion = null;
            resolve(a);
          },
        };
      }),
  );
  asking = turn.catch(() => {});
  return turn;
}

const nothingToAsk = (q: SaveQuestion) => !q.unreachable && !q.conflicts.length && !q.gone_from_romm.length;

/** Settles a game's saves with the player: before Play (`first` null: checks now) or after the
 * game closed (`first`: what the sync couldn't settle). Nothing is decided without them
 * (Pau, 2026-12-16). Null: they stopped (before Play) or chose to decide later; `offline`: they
 * chose to play with this device's save. From a game's info, ask as after play (no Play to
 * stop). */
export async function settleSaves(
  gameId: string,
  game: string,
  first: SaveQuestion | null = null,
  when: SaveQuestion["when"] = first?.when ?? "before_play",
): Promise<{ offline: boolean } | null> {
  let q = first;
  for (let round = 0; round < 6; round++) {
    q ??= await api.checkSaves(gameId).catch((e): SaveQuestion => ({ game_id: gameId, when, unreachable: String(e), sign_in: false, has_save: true, conflicts: [], gone_from_romm: [] }));
    q = { ...q, when };
    if (nothingToAsk(q)) {
      delete lib.saveIssues[gameId];
      return { offline: false };
    }
    const a = await askSaves(game, q);
    if (a === null) {
      lib.saveIssues[gameId] = q.unreachable ? "Saves not synced" : q.conflicts.length ? "Save conflict" : "Save gone from RomM";
      if (q.conflicts.length) absorbSaveReport({ uploaded: [], downloaded: [], conflicts: q.conflicts, errors: [] });
      return null;
    }
    if (a === "offline") return { offline: true };
    if (a !== "retry") {
      const files = (q.conflicts.length ? q.conflicts : q.gone_from_romm).map((c) => c.file_name);
      try {
        for (const f of files) await api.resolveSaveConflict(gameId, f, a);
        lib.saveConflicts = lib.saveConflicts.filter((c) => !(c.game_id === gameId && files.includes(c.file_name)));
      } catch (e) {
        lib.notice = `${game}'s save was not settled: ${e}`;
      }
    }
    q = null; // check again: the answer may have more to settle, or RomM may be back
  }
  return null;
}

/** When the game's save must be converted for the emulator starting and Settings says to
 * ask: asks. Returns the choice, null to use the setting, or undefined when cancelled. The
 * saves were just checked (`settleSaves`), so this doesn't sync them again. */
async function askSaveConversion(g: Game): Promise<SaveChoice | null | undefined> {
  const [plan, settings] = await Promise.all([api.saveConversion(g.id, null, true).catch(() => null), api.syncSettings().catch(() => null)]);
  if (!plan || (settings && settings.save_conversion !== "ask")) return null;
  revealMainWindow(); // the question needs Romora's window
  return new Promise((resolve) => {
    lib.saveConvert = {
      game: g.name,
      plan,
      answer: (choice, remember) => {
        lib.saveConvert = null;
        if (choice && remember) api.setSaveConversion(choice).catch(() => {});
        resolve(choice ?? undefined);
      },
    };
  });
}

/** Opening a game (a cover, a shortcut): plays it when its way to play is chosen and installed,
 * else shows its info to pick one; a game stopped on missing BIOS shows that help instead. */
export async function playOrShow(g: Game, onInfo: (g: Game, cover: string | null) => void, cover: string | null = null) {
  const stopped = lib.installs[g.id]?.problem;
  if (stopped) {
    revealMainWindow();
    lib.biosHelp = { gameId: g.id, game: g.name, missing: stopped };
    return;
  }
  const choice = await api.gameChoice(g.id).catch(() => null);
  if (choice && lib.apps.some((a) => a.id === choice)) playGame(g);
  else {
    revealMainWindow();
    onInfo(g, cover);
  }
}

export async function playGame(g: Game) {
  if (lib.playing && !["finished", "failed"].includes(lib.playing.stage)) {
    lib.notice = "A game is already running.";
    return;
  }
  // The cover's blue fills while a game with a save issue catches up.
  const checking = settleSaves(g.id, g.name);
  const saves = lib.saveIssues[g.id] && lib.pullingSave[g.id] === undefined ? await pullSaveThenPlay(g.id, checking) : await checking;
  if (!saves) return; // stopped
  const saveChoice = await askSaveConversion(g);
  if (saveChoice === undefined) return; // cancelled
  lib.playing = { id: g.id, stage: "preparing", with: null, message: null, minutes: null };
  patch(g.id, { last_played: Math.floor(Date.now() / 1000) }); // most recent goes first
  try {
    await api.playGame(g.id, null, family() === "playstation" ? "playstation" : "xbox", saveChoice, saves.offline);
  } catch (e) {
    lib.playing = null;
    lib.notice = `Could not play ${g.name}: ${e}`;
    revealMainWindow();
  }
}

function onStatus(s: GameStatus) {
  if (s.setup_only) return;
  const name = lib.games.find((g) => g.id === s.id)?.name ?? "The game";
  // Saves left waiting after play (Android) settle later; that's not about what's playing.
  if (s.stage === "saves_synced") {
    delete lib.saveIssues[s.id];
    if (s.message) lib.notice = s.message;
    return;
  }
  if (s.stage === "saves_not_synced") {
    // The player is asked what to do (`save-question`); the card shows it until then.
    lib.saveIssues[s.id] ??= "Saves not synced after playing";
    return;
  }
  lib.playing = s;
  if (s.stage === "failed" && s.missing_bios) {
    lib.biosHelp = { gameId: s.id, game: name, missing: s.missing_bios };
    lib.playing = null;
  } else if (s.stage === "failed") {
    lib.notice = `Could not play ${name}: ${s.message ?? "unknown error"}`;
    lib.noticeAction = null;
    lib.playing = null;
  } else if (s.stage === "finished") {
    lib.playing = null;
    // Playing records the way it was played when none was picked yet.
    void loadSetups();
    if (s.message) lib.notice = s.message;
  } else if (s.stage === "returned_to_app") {
    lib.playing = null;
    // Short note only: the saves sync by themselves once the game has written them.
    if (s.message) lib.notice = s.message;
    lib.noticeAction = null;
  } else if (s.stage === "running" && s.message) {
    lib.notice = s.message;
  }
}

/** What removing a game takes off this device, by the same rules as the core's `remove_game`:
 * its file only when deleting local files is allowed, and its port or emulator when no other
 * game plays with it. Null when there's nothing to remove. */
export function removal(g: Game): { rom: boolean; app: GameSetup | null } | null {
  const rom = g.downloaded && g.deletable && lib.allowDeleteLocal;
  const s = lib.setups[g.id];
  const shared = !!s && Object.entries(lib.setups).some(([id, o]) => id !== g.id && o.option === s.option);
  const app = s?.installed && !shared ? s : null;
  return rom || app ? { rom, app } : null;
}

/** The confirm line for removing a game: what goes, and that saves stay. */
export function removalNote(g: Game): string {
  const r = removal(g);
  const way = r?.app ? `its ${r.app.kind === "emulator" ? "emulator" : "port"}` : "";
  if (r?.rom) return way ? `The game and ${way} go; saves stay.` : "Saves stay.";
  return `Only ${way} goes; the game and saves stay.`;
}

export async function removeGame(g: Game) {
  try {
    const removed = await api.removeGame(g.id);
    if (removed.rom) patch(g.id, { downloaded: false });
    if (removed.app) await loadApps();
  } catch (e) {
    lib.notice = `Could not remove ${g.name}: ${e}`;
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
  if (await api.needsReinstall(id).catch(() => false)) lib.reinstall = { id, name, install };
  else await install();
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

export async function uninstallApp(id: string, name = "it") {
  if (lib.removing[id]) return;
  lib.removing[id] = true;
  try {
    await api.uninstallApp(id);
  } catch (e) {
    const s = String(e);
    // Windows refuses to delete files a running program has open (os error 5 or 32).
    lib.notice = /os error (5|32)/.test(s)
      ? `Windows wouldn't let Romora delete some of ${name}'s files. Close ${name} if it's running, then try again.`
      : `Could not remove ${name}: ${s}`;
  } finally {
    await loadApps();
    delete lib.removing[id];
  }
}

let listening = false;

/** Notes which games' saves are out of sync after a sync. `gameId` is the game that was synced,
 * so a clean report clears its issue. */
export function absorbSaveReport(r: SyncReport, gameId?: string) {
  for (const c of r.conflicts) lib.saveIssues[c.game_id] = "Save conflict";
  if (r.conflicts.length) {
    // Newly asked conflicts replace older ones for the same file.
    const key = (c: SaveConflict) => c.game_id + "/" + c.file_name;
    const fresh = new Set(r.conflicts.map(key));
    lib.saveConflicts = [...lib.saveConflicts.filter((c) => !fresh.has(key(c))), ...r.conflicts];
  }
  for (const p of r.not_downloaded ?? []) lib.saveIssues[p.game_id] = "Latest save not downloaded";
  if (!gameId || r.conflicts.some((c) => c.game_id === gameId) || r.not_downloaded?.some((p) => p.game_id === gameId)) return;
  if (r.errors.length) lib.saveIssues[gameId] = r.errors[0];
  else delete lib.saveIssues[gameId];
}

/** Syncs one game's saves now and records the outcome. */
export async function syncSave(id: string) {
  try {
    absorbSaveReport(await api.syncGameSaves(id), id);
  } catch (e) {
    lib.saveIssues[id] = String(e);
  }
}

export function listen() {
  if (listening) return;
  listening = true;
  onSavesSynced((r) => absorbSaveReport(r));
  onSaveQuestion((q) => void settleSaves(q.game_id, lib.games.find((g) => g.id === q.game_id)?.name ?? "This game", q));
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
  onGamesChanged(() => void loadGames());
  // On Android, emulators are installed and removed on Android's own screens; coming back to
  // Romora picks up what changed there.
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") void loadApps();
  });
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
