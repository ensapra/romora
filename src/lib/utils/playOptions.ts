// One line about how well a way to play does, shared by Ways to play and the download picker.
import type { PlayOption, SaveCompat, SaveCompatReport } from "$lib/api/api";
import { compatNote, saveWarningDetail } from "./saves";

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

/** Favourites come first, then green ticks, then warnings. With a save, each group is ordered by what happens to it:
 * it works, then it converts, then unknown, then it starts without it; inside each, the catalogs' order (recommendation, score)
 * stays. Never recommend one the save doesn't work with: the recommendation moves to the first
 * that works (else converts); with none, nothing is recommended. A favourite ("Your pick") stays. */
const SAVE_RANK: Record<string, number> = { works: 0, converts: 1, unknown: 2, new: 3 };
export function recommendForSave(options: PlayOption[], compat: SaveCompatReport | null | undefined): PlayOption[] {
  const statusRank = (o: PlayOption) => Number(playStatus(o, compat?.options[o.id], compat?.file).kind !== "ok");
  const priority = (a: PlayOption, b: PlayOption) => Number(b.favourite) - Number(a.favourite) || statusRank(a) - statusRank(b);
  if (!compat?.file) return [...options].sort(priority);
  const rank = (o: PlayOption) => SAVE_RANK[compat.options[o.id] ?? "unknown"] ?? 2;
  const ok = (o: PlayOption) => rank(o) <= 1;
  const current = options.find((o) => o.recommended);
  const keep = current && (current.favourite || ok(current));
  const best = keep ? current : options.find((o) => rank(o) === 0) ?? options.find((o) => rank(o) === 1);
  return options
    .map((o, i) => ({ o: { ...o, recommended: o.id === best?.id }, i }))
    .sort((a, b) => priority(a.o, b.o) || rank(a.o) - rank(b.o) || Number(b.o.recommended) - Number(a.o.recommended) || a.i - b.i)
    .map((x) => x.o);
}

/** How many ways to play show before "Show more" (game info and the play picker alike). */
export const FIRST_OPTIONS = 4;

/** The top few ways to play (never more than FIRST_OPTIONS), or all of them when `all`. The one
 * picked (`keep`) always shows: when it ranks lower, it takes the last place. */
export function firstOptions(options: PlayOption[], all: boolean, keep: string | null) {
  if (all) return options;
  const at = options.findIndex((o) => o.id === keep);
  if (at < FIRST_OPTIONS) return options.slice(0, FIRST_OPTIONS);
  return [...options.slice(0, FIRST_OPTIONS - 1), options[at]];
}

/** The icon a way to play shows: `ok` when it works fully here, else its main problem. */
export type StatusKind = "ok" | "install" | "launch" | "program" | "save" | "unknown" | "local";

/** One status for a way to play, worst problem first: it can't be installed here, Romora can't
 * start the game, it starts without your current save, the save may not carry over, saves stay
 * on this device. `lines` explains: the main point, then any other problems and notes. */
export function playStatus(o: PlayOption, compat?: SaveCompat | null, saveFile?: string | null): { kind: StatusKind; lines: string[] } {
  const s = o.support;
  const file = saveFile ? ` (${saveFile})` : "";
  const issues: { kind: StatusKind; text: string }[] = [];
  if (s && !s.install) issues.push({ kind: "install", text: "Can't be installed here" });
  if (s?.launch === "no") issues.push({ kind: "launch", text: "Romora can't start the game with it" });
  if (s?.launch === "program") issues.push({ kind: "program", text: "Play opens the program; pick your game there" });
  if (compat === "new") issues.push({ kind: "save", text: `${compatNote(compat)}${file}` });
  if (compat === "unknown") issues.push({ kind: "unknown", text: `${compatNote(compat)}${file}` });
  const notSynced = saveWarningDetail(o) ?? (!o.saves && s && !s.saves ? "Saves stay on this device, not synced with RomM" : null);
  if (notSynced) issues.push({ kind: "local", text: notSynced });
  const notes = [...(compat === "converts" ? [`${compatNote(compat)}${file}`] : []), ...(s?.notes ?? [])];
  if (!issues.length) return { kind: "ok", lines: ["Works here: installs, starts the game and syncs saves", ...notes] };
  return { kind: issues[0].kind, lines: [...issues.map((i) => i.text), ...notes.filter((n) => !issues.some((i) => i.text === n))] };
}
