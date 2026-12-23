// How Romora writes sizes, times and counts, the same everywhere.

/** "4.2 GB", "310 MB", "12 KB": one decimal while the number is small enough for it to matter. */
export function formatBytes(n: number): string {
  for (const [unit, size] of [["TB", 1e12], ["GB", 1e9], ["MB", 1e6]] as const) {
    if (n >= size) return `${Number((n / size).toFixed(n >= 100 * size ? 0 : 1))} ${unit}`;
  }
  return `${n > 0 ? Math.max(1, Math.round(n / 1e3)) : 0} KB`;
}

/** "1 game", "3 games". */
export const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** An ISO time, or seconds since 1970 as a number or its digits. */
const toDate = (t: string | number) => (typeof t === "number" || /^\d+$/.test(t) ? new Date(Number(t) * 1000) : new Date(t));

/** "7 Dec 2026", or nothing when there is no date. */
export const formatDate = (t: string | number | null | undefined): string =>
  t ? toDate(t).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" }) : "";

/** When something happened: "just now", "12 min ago", "3 h ago", "2 days ago", then its date. */
export function timeAgo(t: string | number): string {
  const mins = Math.floor((Date.now() - toDate(t).getTime()) / 60_000);
  if (mins < 1) return "just now";
  if (mins < 60) return `${mins} min ago`;
  if (mins < 60 * 24) return `${Math.floor(mins / 60)} h ago`;
  const days = Math.floor(mins / 1440);
  return days < 30 ? `${plural(days, "day")} ago` : formatDate(t);
}

/** How long something takes: "40 s", "12 min", "1 h 5 min". A dash when nobody knows. */
export function duration(secs: number | null): string {
  if (secs === null || !isFinite(secs)) return "—";
  if (secs < 60) return `${Math.max(1, Math.round(secs))} s`;
  const mins = Math.round(secs / 60);
  return mins < 60 ? `${mins} min` : `${Math.floor(mins / 60)} h ${mins % 60} min`;
}
