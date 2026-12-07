import type { Game } from "$lib/api/api";

/** Most recently played first; games never played keep their order (by name) after them. */
export function byRecentPlay(games: Game[]): Game[] {
  return games
    .map((g, i) => ({ g, i }))
    .sort((a, b) => (b.g.last_played ?? -Infinity) - (a.g.last_played ?? -Infinity) || a.i - b.i)
    .map((x) => x.g);
}
