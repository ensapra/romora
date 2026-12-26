// Where to find pictures of games, asked of the covers Addons in use (Settings › Addons) and
// remembered for the session. Pictures are fetched from those places when first shown and kept in the cache folder.
// Every caller gets an empty list at first; the answer arrives a moment later, batched.
import { SvelteMap } from "svelte/reactivity";
import { api, type CoverQuery } from "$lib/api/api";
import { famousGames } from "$lib/utils/famousGames";

/** The empty list handed out while a lookup has no answer (yet), to tell it from "no pictures". */
export const UNANSWERED: string[] = [];

const answers = new SvelteMap<string, string[]>();
const pending = new Set<string>();
let generation = 0;
const waiting = new Map<string, CoverQuery>();
let flushing: ReturnType<typeof setTimeout> | undefined;

async function flush() {
  flushing = undefined;
  const batch = [...waiting];
  waiting.clear();
  const version = generation;
  let out: string[][];
  try {
    out = await api.addonCovers(batch.map(([, q]) => q));
  } catch {
    // A transient failure must not become a permanent empty answer.
    if (version === generation) batch.forEach(([key]) => pending.delete(key));
    return;
  }
  if (version !== generation) return;
  batch.forEach(([key], i) => {
    pending.delete(key);
    answers.set(key, out[i] ?? []);
  });
}

/** Addresses to try for a game's picture, best first (empty until the Addons answer). */
export function coverUrls(q: CoverQuery): string[] {
  const key = JSON.stringify([q.console, q.names ?? [], q.title ?? null, q.kind ?? "boxart"]);
  const known = answers.get(key);
  if (known) return known;
  if (!pending.has(key)) {
    pending.add(key);
    waiting.set(key, q);
    flushing ??= setTimeout(flush, 0);
  }
  return UNANSWERED;
}

/** Covers Addons were switched or changed: ask them again. */
export function coversChanged() {
  generation++;
  pending.clear();
  waiting.clear();
  answers.clear();
}

/** Title-screen pictures to try for a game known only by its title, best guess first. */
export const bannerUrls = (platform: string, title: string) => coverUrls({ console: platform, title, kind: "title" });

/** In-game pictures to try for a game known only by its title. */
export const snapUrls = (platform: string, title: string) => coverUrls({ console: platform, title, kind: "snap" });

/** Box art to try for a game known only by its title. */
export const boxartUrls = (platform: string, title: string) => coverUrls({ console: platform, title, kind: "boxart" });

/** Box art of a console's best-known games, for the Store banner when the player has none. */
export const famousCovers = (platform: string) => {
  const names = famousGames(platform);
  return names.length ? coverUrls({ console: platform, names, kind: "boxart" }) : [];
};
