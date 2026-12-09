// One line about how well a way to play does, shared by Ways to play and the download picker.
import type { PlayOption, SaveCompatReport } from "$lib/api/api";

const TIERS = { S: "Definitive", A: "Complete", B: "Playable", C: "Rough", D: "Experimental" } as const;

/** The score the catalogs give (0 to 5, with how many ratings), when they have one. */
type Rated = PlayOption & { rating?: { score: number; count?: number | null } | null };

export function ratingLine(o: PlayOption): string {
  const r = (o as Rated).rating;
  const parts: string[] = [];
  if (r && r.score > 0) parts.push(`★ ${r.score.toFixed(1)}${r.count ? ` (${r.count})` : ""}`);
  if (o.tier) parts.push(TIERS[o.tier]);
  return parts.join(" · ");
}

/** With a save, ways to play are ordered by what happens to it: it works, then it converts, then
 * unknown, then it starts without it; inside each, the catalogs' order (recommendation, score)
 * stays. Never recommend one the save doesn't work with: the recommendation moves to the first
 * that works (else converts); with none, nothing is recommended. A favourite ("Your pick") stays. */
const SAVE_RANK: Record<string, number> = { works: 0, converts: 1, unknown: 2, new: 3 };
export function recommendForSave(options: PlayOption[], compat: SaveCompatReport | null | undefined): PlayOption[] {
  if (!compat?.file) return options;
  const rank = (o: PlayOption) => SAVE_RANK[compat.options[o.id] ?? "unknown"] ?? 2;
  const ok = (o: PlayOption) => rank(o) <= 1;
  const current = options.find((o) => o.recommended);
  const keep = current && (current.favourite || ok(current));
  const best = keep ? current : options.find((o) => rank(o) === 0) ?? options.find((o) => rank(o) === 1);
  return options
    .map((o, i) => ({ o: { ...o, recommended: o.id === best?.id }, i }))
    .sort((a, b) => rank(a.o) - rank(b.o) || Number(b.o.recommended) - Number(a.o.recommended) || a.i - b.i)
    .map((x) => x.o);
}

/** How many ways to play show before "Show more" (game info and the play picker alike). */
export const FIRST_OPTIONS = 4;

/** The top few ways to play, or all of them when `all`; the one picked (`keep`) always shows. */
export const firstOptions = (options: PlayOption[], all: boolean, keep: string | null) =>
  all ? options : options.filter((o, i) => i < FIRST_OPTIONS || o.id === keep);
