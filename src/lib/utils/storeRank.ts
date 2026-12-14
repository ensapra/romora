// How the Store picks and orders what it shows: relevance for the banner and For you, and ports
// stacked by game in a console's folder. Pure functions, tested in storeRank.test.ts.
import type { GameRef, StoreItem } from "$lib/api/api";
import { supportScore } from "./ports";
import { titleKey } from "./titles";

/** What the player has, as the Store weighs it. */
export type Mine = {
  /** `platform|title` keys of the player's games (see `gameKey`). */
  games: Set<string>;
  /** `platform|igdb` keys of the player's games RomM matched to IGDB. */
  igdb?: Set<string>;
  /** How many games the player has per console. */
  perConsole: Map<string, number>;
};

export const gameKey = (platform: string, title: string) => `${platform}|${titleKey(title)}`;

/** Whether the player has this game: same console, and the same IGDB game or title or other
 * name (`sameGame`). */
export const owns = (mine: Mine, g: GameRef) =>
  [g.title, ...(g.aka ?? [])].some((t) => mine.games.has(gameKey(g.platform, t))) || (g.igdb != null && !!mine.igdb?.has(`${g.platform}|${g.igdb}`));

/** Whether it has a picture of its own from its source (not a guessed one). */
export const hasOwnArt = (i: StoreItem) =>
  !!(i.kind === "emulator" ? i.art : i.banner || i.pictures?.cover || i.pictures?.hero || i.games.some((g) => g.cover));

/**
 * How relevant an entry is, higher first: players' rating (trusted more with more reviews),
 * how many players it has, whether it plays something the player owns, and whether it has its
 * own pictures. What Romora fully supports (setup, saves, starting the game) rises.
 */
export function relevance(i: StoreItem, mine: Mine, maxPopularity: number): number {
  let r = 0;
  if (i.rating?.score) r += (i.rating.score / 5) * 2 * Math.min(1, (i.rating.count ?? 1) / 25);
  if (i.popularity) r += (2 * Math.log10(i.popularity + 1)) / Math.log10(Math.max(maxPopularity, 9) + 1);
  if (i.kind === "emulator" ? i.systems.some((s) => mine.perConsole.has(s)) : i.games.some((g) => owns(mine, g))) r += 3;
  if (hasOwnArt(i)) r += 0.5;
  // Fully supported first: installs, Play starts the game, Romora sets it up and syncs saves.
  r += supportScore(i.support) * 0.2;
  // No longer updated, or reported broken by players: sinks.
  if (i.ended) r -= 1.5;
  if (i.reports?.broken) r -= 2 * Math.min(1, i.reports.broken / Math.max(1, i.rating?.count ?? 1));
  return r;
}

export type Ranked = { item: StoreItem; score: number };

/** Every entry with its relevance, most relevant first. */
export function rank(items: StoreItem[], mine: Mine): Ranked[] {
  const max = items.reduce((m, i) => Math.max(m, i.popularity ?? 0), 0);
  return items.map((item) => ({ item, score: relevance(item, mine, max) })).sort((a, b) => b.score - a.score);
}

/**
 * The banner: new entries (last 30 days) and trending ones, taking turns. Only relevant ones
 * make it: with their own pictures, installable here, and in the top half by relevance, so a
 * brand new entry nobody plays yet doesn't take the Store's front page.
 */
export function featured(ranked: Ranked[], now = Date.now()): { item: StoreItem; tag: "New" | "Trending" }[] {
  const month = now - 30 * 86_400_000;
  const bar = ranked[Math.floor(ranked.length / 2)]?.score ?? 0;
  const fit = ranked.filter((r) => r.score >= bar && r.score > 0.5 && hasOwnArt(r.item) && r.item.support?.install !== false);
  const fresh = fit.filter((r) => r.item.added && Date.parse(r.item.added) >= month).slice(0, 3);
  const hot = fit.filter((r) => !fresh.includes(r)).slice(0, 3);
  const out: { item: StoreItem; tag: "New" | "Trending" }[] = [];
  for (let n = 0; n < Math.max(fresh.length, hot.length); n++) {
    if (fresh[n]) out.push({ item: fresh[n].item, tag: "New" });
    if (hot[n]) out.push({ item: hot[n].item, tag: "Trending" });
  }
  return out;
}

/** Ports of one game in one console's folder: one tile, or a stack when there are several. */
export type GameStack = { key: string; title: string; ports: StoreItem[] };

/** A console's ports stacked by game, each stack in the order given (pass them ranked). */
export function stackByGame(ports: StoreItem[], console: string): GameStack[] {
  const stacks = new Map<string, GameStack>();
  for (const p of ports) {
    const g = p.games.find((x) => x.platform === console) ?? p.games[0];
    if (!g) continue;
    const key = gameKey(console, g.title);
    const s = stacks.get(key);
    if (s) s.ports.push(p);
    else stacks.set(key, { key, title: g.title, ports: [p] });
  }
  return [...stacks.values()];
}
