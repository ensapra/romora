// A game's saves staying in step with RomM: syncing them, and asking the player when only they can
// decide which copy stays.
import { api, type SyncReport, type SaveConflict, type Game, type SaveChoice, type SaveQuestion } from "$lib/api/api";
import type { SaveAnswer } from "$lib/features/play/SaveQuestionDialog.svelte";
import { revealMainWindow } from "$lib/platform/windowControls";
import { lib } from "./state.svelte";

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

const nothingToAsk = (q: SaveQuestion) => !q.unreachable && !q.conflicts.length && !q.gone_from_romm.length && !q.unused;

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
  let offline = false;
  for (let round = 0; round < 6; round++) {
    q ??= await api.checkSaves(gameId).catch((e): SaveQuestion => ({ game_id: gameId, when, unreachable: String(e), sign_in: false, has_save: true, conflicts: [], gone_from_romm: [] }));
    // Playing without RomM: what needs RomM waits, which save to use on this device doesn't.
    q = { ...q, when, ...(offline && { unreachable: null, conflicts: [], gone_from_romm: [] }) };
    if (nothingToAsk(q)) {
      if (!offline) delete lib.saveIssues[gameId];
      return { offline };
    }
    const a = await askSaves(game, q);
    if (a === null) {
      lib.saveIssues[gameId] = q.unreachable ? "Saves not synced" : q.conflicts.length ? "Save conflict" : q.gone_from_romm.length ? "Save gone from RomM" : "Save not used yet";
      if (q.conflicts.length) absorbSaveReport({ uploaded: [], downloaded: [], conflicts: q.conflicts, errors: [] });
      return null;
    }
    if (a === "offline") {
      offline = true;
      continue;
    }
    if (typeof a === "object") {
      try {
        await api.settleUnusedSaves(gameId, a.keep, q.unused?.files.map((f) => f.file_name) ?? []);
      } catch (e) {
        lib.notice = `${game}'s save was not settled: ${e}`;
        return null;
      }
    } else if (a !== "retry") {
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
export async function askSaveConversion(g: Game): Promise<SaveChoice | null | undefined> {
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
