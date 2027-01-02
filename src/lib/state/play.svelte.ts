// Playing a game: its saves first, then the game, then what the core says about it.
import { api, type Game, type GameStatus, type SaveChoice } from "$lib/api/api";
import { family } from "$lib/input/input.svelte";
import { revealMainWindow } from "$lib/platform/windowControls";
import { lib, loadSetups, patchGame } from "./state.svelte";
import { artElsewhere } from "./secondScreen.svelte";
import { askSaveConversion, settleSaves } from "./gameSaves.svelte";

/** Fills the cover's blue while `work` (the save check before Play) runs; resolves with its
 * result once the blue is full, or at once when the player stopped (null). */
function pullSaveThenPlay<T>(id: string, work: Promise<T | null>): Promise<T | null> {
  lib.pullingSave[id] = 0;
  let done = false;
  let last = performance.now();
  const synced = work.finally(() => (done = true));
  // A hidden window draws no frames (a shortcut's game starts with Romora hidden): just wait.
  if (document.hidden) return synced.finally(() => void delete lib.pullingSave[id]);
  return new Promise((resolve) => {
    let stopped = false;
    void work.then((result) => {
      if (result !== null) return;
      stopped = true;
      delete lib.pullingSave[id];
      resolve(null);
    }, () => {});
    const tick = (now: number) => {
      if (stopped) return;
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

/** The game whose saves are being checked before it starts: a second press must not start it twice,
 * or have its error clear the first one's `lib.playing`. */
let starting: Game | null = null;

export async function playGame(g: Game) {
  if (starting) {
    if (starting.id !== g.id) lib.notice = `${starting.name} is already starting.`;
    return;
  }
  if (lib.playing && !["finished", "failed"].includes(lib.playing.stage)) {
    lib.notice = "A game is already running.";
    // It can sit behind the home screen of the other screen, where Romora can't see it closed.
    if (artElsewhere()) lib.noticeAction = { for: lib.notice, label: "I closed it", run: () => ((lib.notice = ""), void api.raiseGameArt()) };
    return;
  }
  starting = g;
  const ready = await savesReady(g).finally(() => (starting = null));
  if (!ready) return;
  lib.playing = { id: g.id, stage: "preparing", with: null, message: null, minutes: null };
  patchGame(g.id, { last_played: Math.floor(Date.now() / 1000) }); // most recent goes first
  try {
    await api.playGame(g.id, null, family() === "playstation" ? "playstation" : "xbox", ready.convert, ready.offline);
  } catch (e) {
    lib.playing = null;
    patchGame(g.id, { last_played: g.last_played });
    lib.notice = `Could not play ${g.name}: ${e}`;
    revealMainWindow();
  }
}

/** Settles the game's saves with the player. Null: they stopped. */
async function savesReady(g: Game): Promise<{ offline: boolean; convert: SaveChoice | null } | null> {
  // The cover's blue fills while a game with a save issue catches up.
  const checking = settleSaves(g.id, g.name);
  const saves = lib.saveIssues[g.id] && lib.pullingSave[g.id] === undefined ? await pullSaveThenPlay(g.id, checking) : await checking;
  if (!saves) return null;
  const convert = await askSaveConversion(g);
  return convert === undefined ? null : { offline: saves.offline, convert };
}

export function onStatus(s: GameStatus) {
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
