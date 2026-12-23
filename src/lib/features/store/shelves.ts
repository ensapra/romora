// What goes in each row of the Store, from its entries with the most relevant first.
import type { StoreItem } from "$lib/api/api";
import { consoleName, consoleRank, inRomm } from "$lib/utils/consoles";
import { owns, type Mine, type Ranked } from "$lib/utils/storeRank";

/** An entry in a row, and the console it is there for. */
export interface Shelved { item: StoreItem; console?: string }
export interface ConsoleShelf { id: string; ports: StoreItem[]; emulators: StoreItem[]; have: number }

const ROW = 12;

export const consolesOf = (i: StoreItem) => (i.kind === "emulator" ? i.systems : [...new Set(i.games.map((g) => g.platform))]);

/** Ports of games the player has; with none, the most relevant ports. */
export function forYou(items: StoreItem[], mine: Mine, installed: (i: StoreItem) => boolean): Shelved[] {
  const ports = items.filter((i) => i.kind !== "emulator" && !installed(i));
  const owned = ports.flatMap((item) => {
    const game = item.support?.install === false ? undefined : item.games.find((g) => owns(mine, g));
    return game ? [{ item, console: game.platform }] : [];
  });
  return owned.length ? owned : ports.slice(0, ROW).map((item) => ({ item }));
}

/** The best emulator for each console the player has games for (most games first), then other
 * well-rated ones. Installed ones stay, marked, so the row shows what's covered. */
export function usefulEmulators(items: StoreItem[], mine: Mine): Shelved[] {
  const emulators = items.filter((i) => i.kind === "emulator" && i.support?.install !== false);
  const row = new Map<string, Shelved>();
  for (const [console] of [...mine.perConsole].sort((a, b) => b[1] - a[1])) {
    const best = emulators.find((e) => e.systems.includes(console) && !row.has(e.id));
    if (best) row.set(best.id, { item: best, console });
  }
  for (const item of emulators) if (row.size < ROW && !row.has(item.id)) row.set(item.id, { item });
  return [...row.values()];
}

export const popular = (items: StoreItem[]): Shelved[] =>
  [...items].sort((a, b) => (b.popularity ?? 0) - (a.popularity ?? 0)).slice(0, ROW).map((item) => ({ item }));

/** Newest first, but only from the relevant half, so new entries nobody plays don't fill the row. */
export const newest = (ranked: Ranked[]): Shelved[] =>
  ranked.slice(0, Math.ceil(ranked.length / 2)).map((r) => r.item).filter((i) => i.added)
    .sort((a, b) => Date.parse(b.added!) - Date.parse(a.added!)).slice(0, ROW).map((item) => ({ item }));

/** Every console RomM presents (see `inRomm`) with its ports and emulators; an emulator for several
 * consoles is in each. */
export function byConsole(items: StoreItem[], installed: (i: StoreItem) => boolean): ConsoleShelf[] {
  const by = new Map<string, ConsoleShelf>();
  for (const i of items) {
    for (const id of consolesOf(i).filter(inRomm)) {
      const shelf = by.get(id) ?? { id, ports: [], emulators: [], have: 0 };
      by.set(id, shelf);
      (i.kind === "emulator" ? shelf.emulators : shelf.ports).push(i);
      if (installed(i)) shelf.have++;
    }
  }
  return [...by.values()].sort((a, b) => consoleRank(a.id) - consoleRank(b.id) || consoleName(a.id).localeCompare(consoleName(b.id)));
}
