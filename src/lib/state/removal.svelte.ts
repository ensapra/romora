// Taking games, ports and emulators off this device.
import { api, type Game, type GameSetup } from "$lib/api/api";
import { lib, loadApps, patchGame } from "./state.svelte";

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
    if (removed.rom) patchGame(g.id, { downloaded: false });
    if (removed.app) await loadApps();
  } catch (e) {
    lib.notice = `Could not remove ${g.name}: ${e}`;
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
