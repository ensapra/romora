import type { PlayOption, SaveCompat } from "./api";

/** The one-line warning for a way to play whose saves stay on this device, or null when they
 * sync (or its consoles have none). Ports decide it with their setup profile once installed. */
export function saveWarning(o: Pick<PlayOption, "saves" | "name">): string | null {
  const s = o.saves;
  if (!s || s.state !== "not_synced") return null;
  return "Saves stay on this device, not synced with RomM";
}

/** Why they stay, in full, for the warning's tooltip. */
export function saveWarningDetail(o: Pick<PlayOption, "saves" | "name">): string | null {
  const s = o.saves;
  if (!s || s.state !== "not_synced") return null;
  return `Saves from ${o.name} are not synced with RomM: ${s.reason}`;
}

/** One line on whether the game's current save works with a way to play, or null when the
 * game has no save yet. */
export function compatNote(c: SaveCompat | null | undefined): string | null {
  if (c === "works") return "Your current save works here";
  if (c === "new") return "Starts without your current save";
  if (c === "unknown") return "May not use your current save";
  return null;
}
