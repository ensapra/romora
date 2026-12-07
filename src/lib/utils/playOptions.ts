// One line about how well a way to play does, shared by Ways to play and the download picker.
import type { PlayOption } from "$lib/api/api";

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
