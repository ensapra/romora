// App-wide state shared by the tabs: the games, what is installed and what is going on.
import { api, type DownloadJob, type SaveConflict, type Game, type GameSetup, type GameStatus, type Installed, type MissingBios, type SaveChoice, type SaveConversionPlan, type SaveQuestion } from "$lib/api/api";
import type { SaveAnswer } from "$lib/features/play/SaveQuestionDialog.svelte";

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
  /** Android: copies from elsewhere to uninstall before their `install` can run, asked about one at
   * a time ("Update all" can find several; ReinstallDialog). */
  reinstalls: [] as Reinstall[],
  /** Uninstalling `name` would delete saves Romora can't bring back first: asked (UninstallAnywayDialog). */
  uninstallAnyway: null as { name: string; why: string; answer: (yes: boolean) => void } | null,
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
  /** They have been read once: until then nothing is known about what can be played. */
  setupsKnown: false,
  /** Settings › Library › "Allow deleting local files": off, removing a game never deletes its
   * file (or saves), only its port or emulator. The core enforces it; this shapes the buttons. */
  allowDeleteLocal: false,
});

export type Reinstall = {
  id: string;
  name: string;
  install: () => Promise<void>;
  /** The download is here already, and its signature isn't the installed copy's. */
  clash?: boolean;
};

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
  lib.setups = await api.gameSetups().catch(() => lib.setups);
  lib.setupsKnown = true;
}

export function patchGame(id: string, change: Partial<Game>) {
  lib.games = lib.games.map((g) => (g.id === id ? { ...g, ...change } : g));
}
