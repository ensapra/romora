import type { PlayOption } from "./api";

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
