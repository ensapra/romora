// Covers for games the library list has none cached for yet, fetched once and shared by every
// view that shows a game outside its card (Downloads rows, the Store banner).
import { api, type Game } from "$lib/api/api";
import { art, coverSrc } from "./artwork.svelte";

const fetched = $state<Record<string, string | null>>({});
let seen = art.version;

/** Call from an effect with the games about to be shown. */
export function wantCovers(games: Game[]) {
  if (art.version !== seen) {
    seen = art.version;
    for (const k of Object.keys(fetched)) delete fetched[k];
  }
  for (const g of games) {
    if (g.cover || !g.has_cover || g.id in fetched) continue;
    fetched[g.id] = null;
    api.gameCover(g.id, "small").then((c) => (fetched[g.id] = coverSrc(c))).catch(() => {});
  }
}

/** A game's cover to show: its cached one, or the one fetched for it. */
export const gameCover = (g: Game): string | null => coverSrc(g.cover) ?? fetched[g.id] ?? null;
