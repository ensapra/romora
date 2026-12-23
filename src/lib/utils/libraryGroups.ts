// How the Library groups games: by type (first in the list), by console folder (the default),
// by state, by when they were last played, or by letter. Every grouping shows every game, save
// and installed app, with emulators and ports always apart; none drops anything.
// Pure functions, so the rules are tested apart from the UI.

import type { Game, Installed, StoreItem } from "$lib/api/api";
import { consoleName, consoleRank } from "./consoles";
import { byRecentPlay } from "./order";
import { availableHere } from "./ports";

export type LibraryGroup = "console" | "type" | "state" | "letter" | "played";
export const libraryGroups: { id: LibraryGroup; label: string; hint: string }[] = [
  { id: "console", label: "Console", hint: "A folder per console: its games, then its ports, then its emulators." },
  { id: "type", label: "Type", hint: "ROMs, then emulators, then ports, then saves of games not in your library." },
  { id: "state", label: "State", hint: "Ready to play, needs a way to play, not downloaded, then saves only." },
  { id: "played", label: "Last played", hint: "This week, this month, earlier, then never played." },
  { id: "letter", label: "A–Z", hint: "Alphabetical, split by first letter." },
];

/** Ready: the ROM plus an installed way to play. Setup: the ROM, but no way to play yet. */
export type GameState = "ready" | "setup" | "missing";

export type GameSection = { id: string; title: string; list: Game[] };

export const matching = (games: Game[], query: string) => {
  const q = query.trim().toLowerCase();
  return q ? games.filter((g) => g.name.toLowerCase().includes(q)) : games;
};

const stateOrder: GameState[] = ["ready", "setup", "missing"];
const stateTitle: Record<GameState, string> = { ready: "Ready to play", setup: "Needs a way to play", missing: "Not downloaded" };

/** Ready to play first, then the ones that need a way to play, then the rest, then games only
 * a save is known for (their ROM isn't in the library, so they can't be downloaded); each by
 * recent play. */
export function byState(games: Game[], state: (g: Game) => GameState): GameSection[] {
  const roms = games.filter((g) => !g.save_only);
  return [
    ...stateOrder.map((s) => ({ id: s, title: stateTitle[s], list: byRecentPlay(roms.filter((g) => state(g) === s)) })),
    { id: "saves", title: "Saves only", list: byRecentPlay(games.filter((g) => g.save_only)) },
  ].filter((s) => s.list.length);
}

/** The Type grouping's game sections: ROMs, and saves of games not in the library. Emulators
 * and ports sit between the two in the Library. */
export function byType(games: Game[], state: (g: Game) => GameState) {
  return {
    roms: readyFirst(games.filter((g) => !g.save_only), state),
    saves: byRecentPlay(games.filter((g) => g.save_only)),
  };
}

/** Installed apps whose name (or id) matches the search, so a search narrows them like games. */
export function appsMatching<T extends { id: string }>(apps: T[], query: string, name: (a: T) => string): T[] {
  const q = query.trim().toLowerCase();
  return q ? apps.filter((a) => name(a).toLowerCase().includes(q) || a.id.toLowerCase().includes(q)) : apps;
}

/** The same games in one list, ready ones first: a console folder's games. */
export const readyFirst = (games: Game[], state: (g: Game) => GameState) => byState(games, state).flatMap((s) => s.list);

/** The letter a game files under: A to Z, or "#" for digits and symbols (accents fold, "É" is E). */
export function letterOf(name: string): string {
  const c = name.trim().normalize("NFD").replace(/^[^\p{L}\p{N}]+/u, "").charAt(0).toUpperCase();
  return /[A-Z]/.test(c) ? c : "#";
}

/** Sections "#", "A", "B"… holding the games that start with it, each in name order. */
export function byLetter(games: Game[]): GameSection[] {
  const groups = new Map<string, Game[]>();
  for (const g of [...games].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true })))
    groups.set(letterOf(g.name), [...(groups.get(letterOf(g.name)) ?? []), g]);
  return [...groups].sort(([a], [b]) => a.localeCompare(b)).map(([l, list]) => ({ id: l, title: l, list }));
}

const DAY = 86_400;
/** This week, this month, earlier, never: by the last play here or on another device. */
export function byLastPlayed(games: Game[], now = Date.now() / 1000): GameSection[] {
  const buckets: [string, string, (t: number | null) => boolean][] = [
    ["week", "This week", (t) => t !== null && now - t < 7 * DAY],
    ["month", "This month", (t) => t !== null && now - t >= 7 * DAY && now - t < 30 * DAY],
    ["earlier", "Earlier", (t) => t !== null && now - t >= 30 * DAY],
    ["never", "Never played", (t) => t === null],
  ];
  return buckets
    .map(([id, title, has]) => ({ id, title, list: byRecentPlay(games.filter((g) => has(g.last_played))) }))
    .filter((s) => s.list.length);
}

export type ConsoleFolder = {
  id: string;
  name: string;
  games: Game[];
  ports: { app: Installed; item: StoreItem; title: string }[];
  emulators: { app: Installed; item: StoreItem }[];
  /** Ports in the Store for this console's games that aren't installed. */
  morePorts: number;
  /** Emulators in the Store for this console that aren't installed, so an empty Emulators
   * section can say which one the Store has instead of reading as "there is none". */
  moreEmulators: StoreItem[];
};

/**
 * One folder per console with games or installed ports, in shelf order. Installed emulators join
 * the folders of the consoles they play, so an emulator for many systems adds no empty folders.
 * Installed apps the catalog doesn't know, or that fit no folder, come back as `others`.
 */
export function consoleFolders(games: Game[], apps: Installed[], items: StoreItem[]) {
  const catalog = new Map(items.map((i) => [i.id, i]));
  const folders = new Map<string, ConsoleFolder>();
  const folder = (id: string, name?: string) => {
    if (!folders.has(id)) folders.set(id, { id, name: name ?? consoleName(id), games: [], ports: [], emulators: [], morePorts: 0, moreEmulators: [] });
    return folders.get(id)!;
  };
  for (const g of games) folder(g.platform, g.platform_name).games.push(g);
  const placed = new Set<string>();
  for (const app of apps) {
    const item = catalog.get(app.id);
    if (!item || item.kind === "emulator") continue;
    for (const g of item.games) {
      const f = folder(g.platform);
      if (!f.ports.some((p) => p.app.id === app.id)) f.ports.push({ app, item, title: g.title });
      placed.add(app.id);
    }
  }
  for (const app of apps) {
    const item = catalog.get(app.id);
    if (item?.kind !== "emulator") continue;
    for (const s of item.systems) {
      const f = folders.get(s);
      if (f) (f.emulators.push({ app, item }), placed.add(app.id));
    }
  }
  const installed = new Set(apps.map((a) => a.id));
  for (const i of items) {
    if (installed.has(i.id) || !availableHere(i, false)) continue;
    if (i.kind === "emulator") for (const s of new Set(i.systems)) folders.get(s)?.moreEmulators.push(i);
    else for (const p of new Set(i.games.map((g) => g.platform))) {
      const f = folders.get(p);
      if (f) f.morePorts++;
    }
  }
  return {
    folders: [...folders.values()].sort((a, b) => consoleRank(a.id) - consoleRank(b.id) || a.name.localeCompare(b.name)),
    others: apps.filter((a) => !placed.has(a.id)),
  };
}
