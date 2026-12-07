/** "4.2 GB", "310.5 MB", "12 KB". */
export function formatBytes(n: number) {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(1)} MB`;
  return `${Math.round(n / 1e3)} KB`;
}

/** When something happened, for a person: "just now", "5 min ago", "today at 14:05", "7 Dec 2026". */
export function whenAgo(seconds: number) {
  const d = new Date(seconds * 1000);
  const ago = (Date.now() - d.getTime()) / 1000;
  if (ago < 60) return "just now";
  if (ago < 3600) return `${Math.round(ago / 60)} min ago`;
  if (ago < 86_400 && d.getDate() === new Date().getDate()) return `today at ${d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}`;
  return d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
}
