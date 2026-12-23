// Game shortcuts for other front ends (src-tauri/src/shortcuts.rs, docs/shortcuts.md): making
// them, and playing the game one asks for when it opens Romora.
import { api, onLaunchRequest, type Game } from "$lib/api/api";
import { plural } from "$lib/utils/format";
import { platform } from "$lib/platform/platform.svelte";
import { revealMainWindow } from "$lib/platform/windowControls";
import { playOrShow } from "./play.svelte";
import { lib } from "./state.svelte";

/** Windows (.lnk), Linux (.desktop) and Android (.romora files); not macOS yet. */
export const shortcutsAvailable = () => ["windows", "linux", "android"].includes(platform.info.os);

/** Windows and Linux have a Desktop to put a single game's shortcut on. */
export const desktopShortcuts = () => ["windows", "linux"].includes(platform.info.os);

/** Makes shortcuts for `games` (in the Shortcuts folder, or on the Desktop) and says what
 * happened, as a notice. */
export async function makeShortcuts(games: Game[], where: "folder" | "desktop" = "folder"): Promise<string> {
  const list = games.filter((g) => !g.save_only);
  if (!list.length) return "No games on this device to make shortcuts for yet.";
  try {
    const r = await (where === "desktop" ? api.createDesktopShortcuts(list) : api.createShortcuts(list));
    const made = r.written === 1 && list.length === 1 ? `Shortcut for ${list[0].name} made` : `${plural(r.written, "shortcut")} made`;
    const kept = r.kept.length ? `; ${plural(r.kept.length, "file")} already there kept as they were` : "";
    return `${made} in ${r.folder}${kept}.`;
  } catch (e) {
    return `Couldn't make shortcuts: ${e}`;
  }
}

/** Plays (or shows) the game a shortcut asked for, now and whenever another one arrives. The
 * game list may still be loading at start, so a request waits for it. Returns a stop function. */
export function followLaunchRequests(onInfo: (g: Game, cover: string | null) => void): () => void {
  let waiting: string | null = null;
  const serve = () => {
    if (!waiting || !lib.games.length) return;
    const g = lib.games.find((x) => x.id === waiting);
    const playing = lib.playing && !["finished", "failed"].includes(lib.playing.stage);
    // Anything but playing it needs Romora's window, which a shortcut keeps hidden.
    if (!g || playing) {
      lib.notice = !g ? "That shortcut's game is no longer in your library." : "A game is already running.";
      revealMainWindow();
    } else void playOrShow(g, onInfo);
    waiting = null;
  };
  const check = () =>
    api
      .takeLaunchRequest()
      .then((id) => {
        if (id) (waiting = id), serve();
      })
      .catch(() => {});
  check();
  // Android brings Romora back to the front for a shortcut: ask again then.
  const onVisible = () => document.visibilityState === "visible" && check();
  document.addEventListener("visibilitychange", onVisible);
  const off = onLaunchRequest(check);
  const stopGames = $effect.root(() => {
    $effect(() => {
      if (lib.games.length) serve();
    });
  });
  return () => {
    off();
    stopGames();
    document.removeEventListener("visibilitychange", onVisible);
  };
}
