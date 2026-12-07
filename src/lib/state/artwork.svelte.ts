// Keeps every view's covers in step with the artwork cache and settings.
import { api, imageSrc, inApp } from "$lib/api/api";
import { lib } from "./state.svelte";

/** Bumped whenever covers may have changed: settings, a game's artwork, or a cleared cache. */
export const art = $state({ version: 0 });

/**
 * An <img> src for a cached cover. In the app the version is added so a file replaced at the
 * same path (a refreshed or re-fetched cover) is loaded again instead of shown from the
 * webview's image cache; Romora's file protocol ignores the query.
 */
export function coverSrc(path: string | null): string | null {
  const src = imageSrc(path);
  return src && inApp ? `${src}?v=${art.version}` : src;
}

/**
 * Re-reads the game list (which carries each game's cached cover) and tells every open view to
 * load its covers again, so artwork changes show without a restart.
 */
export async function artworkChanged() {
  lib.games = await api.listGames(false).catch(() => lib.games);
  art.version++;
}
