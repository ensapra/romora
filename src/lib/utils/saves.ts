import type { PlayOption, SaveCompat } from "$lib/api/api";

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
  if (c === "converts") return "Your current save can be converted";
  if (c === "new") return "Starts without your current save";
  if (c === "unknown") return "May not use your current save";
  return null;
}

/** "12 min ago", "3 h ago", "2 days ago", then a date: when a save or backup was written.
 * Takes an ISO time or Unix seconds. */
export function savedWhen(t: string | number): string {
  const d = typeof t === "number" || /^\d+$/.test(t) ? new Date(Number(t) * 1000) : new Date(t);
  const mins = Math.floor((Date.now() - d.getTime()) / 60_000);
  if (mins < 60) return `${Math.max(1, mins)} min ago`;
  if (mins < 60 * 24) return `${Math.floor(mins / 60)} h ago`;
  const days = Math.floor(mins / 1440);
  if (days < 30) return days === 1 ? "1 day ago" : `${days} days ago`;
  return d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
}

/** A save file's size: KB, or MB from 1 MB up. */
export function saveSize(n: number): string {
  return n >= 1024 * 1024 ? `${(n / 1024 / 1024).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`;
}

/** The name players see for a save: the port or emulator it belongs to and when it was written,
 * such as "dusklight_20261221_1918". The file keeps its own name: sync and games go by that. */
export function saveName(program: string | null | undefined, t: string | number): string {
  const d = typeof t === "number" || /^\d+$/.test(t) ? new Date(Number(t) * 1000) : new Date(t);
  const who = (program ?? "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-+|-+$/g, "") || "save";
  if (Number.isNaN(d.getTime())) return who;
  const two = (n: number) => String(n).padStart(2, "0");
  return `${who}_${d.getFullYear()}${two(d.getMonth() + 1)}${two(d.getDate())}_${two(d.getHours())}${two(d.getMinutes())}`;
}

/** What kind of file a save is, such as "GCI" or "ZIP": tells apart two saves of one minute. */
export function saveKind(file: string): string {
  const dot = file.lastIndexOf(".");
  return dot > 0 ? file.slice(dot + 1).toUpperCase() : "";
}
