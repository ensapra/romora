// Candidates from "Awesome Switch Recomp" (https://github.com/AIshihzong/awesome-switch-recomp,
// CC0 1.0): Nintendo Switch and Switch 2 recompilations and native ports, each checked by reading
// its README and refreshed weekly. Only projects it rates Playable (🟢) and that run on Windows,
// Linux or Android are used; builders for many games ("Tool") and early projects are left out.

const DATA_URL = "https://raw.githubusercontent.com/AIshihzong/awesome-switch-recomp/main/data/projects.json";

/** The list's device codes that Romora's port discovery drafts builds for. */
const DEVICES = new Set(["win", "linux", "deck", "android"]);

/**
 * One list entry as a discovery candidate, or null. Switch 2 games are marked "(Switch 2)" in
 * their title; everything else is a Switch game.
 */
export function candidate(p) {
  const repo = typeof p?.repo === "string" && /^[\w.-]+\/[\w.-]+$/.test(p.repo) ? p.repo : null;
  if (!repo || p.st !== "play") return null;
  const devices = String(p.dev ?? "").split(",").map((d) => d.trim());
  if (!devices.some((d) => DEVICES.has(d))) return null;
  const title = String(p.game_en ?? "").trim();
  if (!title || /^(many|any) games/i.test(title)) return null;
  const switch2 = /\(Switch 2\)/i.test(title);
  const game = title.replace(/\s*\(Switch 2\)\s*/i, "").trim();
  const console = switch2 ? "Switch 2" : "Switch";
  return {
    repo,
    platform: switch2 ? "switch-2" : "switch",
    method: "recomp",
    game,
    project: p.name,
    requires: `Your own copy of ${game} (${console})${p.ver && p.ver !== "–" ? `, version ${p.ver}` : ""}`,
    source: "Awesome Switch Recomp",
  };
}

/** Every usable candidate on the list. */
export async function candidates(headers = {}) {
  const r = await fetch(DATA_URL, { headers });
  if (!r.ok) throw new Error(`Awesome Switch Recomp answered ${r.status}`);
  const data = await r.json();
  return (Array.isArray(data?.projects) ? data.projects : []).map(candidate).filter(Boolean);
}
