// "Ports" covers every native version of a console game: static recompilations, decompilation
// ports and other native ports. The player never sees which: they are all just ports.
import type { Support } from "$lib/api/api";

/** How much Romora does with an entry here, higher first: installs, Play starts the game, sets
 * it up, syncs its saves (the same weights as the core's `Support::score`). */
export const supportScore = (s?: Support | null) =>
  s ? (s.install ? 8 : 0) + (s.launch === "direct" ? 4 : 0) + (s.configure ? 2 : 0) + (s.saves ? 1 : 0) : 0;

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

/** A title compared loosely: letters and digits only, lowercase. */
export const titleKey = (t: string) => t.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/** The player's own games that a port plays (same console and title), the way Romora matches
 * ways to play to games. */
export function portGames<G extends { platform: string; name: string }>(
  item: { kind: string; games: { platform: string; title: string }[] },
  games: G[],
): G[] {
  if (item.kind === "emulator") return [];
  return games.filter((g) => item.games.some((ref) => sameGame(ref, g)));
}

/** Whether a port's game and one of the player's games are the same: console and title. */
export const sameGame = (ref: { platform: string; title: string }, g: { platform: string; name: string }) =>
  ref.platform === g.platform && titleKey(ref.title) === titleKey(g.name);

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
