// "Ports" covers every native version of a console game: static recompilations, decompilation
// ports and other native ports. The player never sees which: they are all just ports.
import type { GameRef, Support } from "$lib/api/api";
import { sameTitle } from "./titles";

/** How much Romora does with an entry here, higher first: installs, syncs its saves, Play starts
 * the game, sets it up (the same weights as the core's `Support::score`). */
export const supportScore = (s?: Support | null) =>
  s ? (s.install ? 8 : 0) + (s.saves ? 4 : 0) + (s.launch === "direct" ? 2 : 0) + (s.configure ? 1 : 0) : 0;

/** Whether an entry can be had on this device: it's installed, or it has a build here Romora
 * can install. The Store, the Library's "more in the Store" counts and ways to play all use it. */
export const availableHere = (item: { support?: Support | null }, installed: boolean) => installed || item.support?.install !== false;

/** Whether the Store lists it: available here, and not AI-generated when the player hides those
 * (Settings › Store). Installed ones always show. */
export const inStore = (item: { support?: Support | null; ai?: string | null }, installed: boolean, hideAi: boolean) =>
  installed || (availableHere(item, false) && !(hideAi && item.ai === "generated"));

/** Label for a catalog entry of either kind: ports are all just "Port". */
export function kindLabel(item: { kind: string }): string {
  return item.kind === "emulator" ? "Emulator" : "Port";
}

type Named = { platform: string; title: string; aka?: string[] | null; igdb?: number | null };
const names = (g: Named) => [g.title, ...(g.aka ?? [])];

/** Whether two names point at the same game: same console, and the same IGDB game or the same
 * title (or other name, `aka`), compared by `sameTitle` so "Legend of Zelda, The (USA)" is found.
 * Never a longer title, so "Ocarina of Time 3D" (3DS) or a remake is another game.
 * The core matches ports to games the same way (options.rs `plays`). */
export const sameGame = (a: Named, b: Named) =>
  a.platform === b.platform && ((a.igdb != null && a.igdb === b.igdb) || names(a).some((x) => names(b).some((y) => sameTitle(x, y))));

/** One of the player's games as a game reference, to compare with a port's games. */
export const libraryRef = (g: { platform: string; name: string; igdb?: number | null }) => ({ platform: g.platform, title: g.name, igdb: g.igdb });

/** The player's own games that a port plays (see `sameGame`), the way Romora matches ways to
 * play to games. */
export function portGames<G extends { platform: string; name: string; igdb?: number | null }>(
  item: { kind: string; games: GameRef[] },
  games: G[],
): G[] {
  if (item.kind === "emulator") return [];
  return games.filter((g) => item.games.some((ref) => sameGame(ref, libraryRef(g))));
}

/** Every port of exactly this game (see `sameGame`), in the order given. */
export const portsOf = <T extends { kind: string; games: GameRef[] }>(items: T[], game: GameRef): T[] =>
  items.filter((i) => i.kind !== "emulator" && i.games.some((g) => sameGame(g, game)));

/** The versions shown before "Show more" (newest first in, same order out): a pre-release or
 * nightly newer than the latest stable one, the latest stable, the two stable ones before it,
 * and any the player has installed. */
export function shortVersions<V extends { channel: string; installed?: boolean }>(list: V[]): V[] {
  const latest = list.findIndex((v) => v.channel === "stable");
  if (latest < 0) return list.filter((v, i) => i < 3 || v.installed);
  const keep = new Set<V>();
  const pre = list.slice(0, latest)[0];
  if (pre) keep.add(pre);
  for (const v of list.slice(latest).filter((v) => v.channel === "stable").slice(0, 3)) keep.add(v);
  return list.filter((v) => keep.has(v) || v.installed);
}
