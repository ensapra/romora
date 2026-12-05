// RecompHaven ("Re:Haven", https://recomphaven.com): a hand-checked directory of game
// recompilations, decompilations and native ports, refreshed nightly. Its whole catalog is one
// public data file (MIT License, base data from Recompendium, also MIT; robots.txt allows all),
// and it publishes two RSS feeds: new releases and newly added projects.
//
// Port discovery (scripts/discover-ports.mjs) uses it to add ports and to update the ones the
// catalog already has. The app itself never talks to RecompHaven.

export const DATA_URLS = [
  "https://recomphaven.com/data/recomps.js",
  // The same file in the site's own repository, in case the site is down.
  "https://raw.githubusercontent.com/rikuwru/recomphaven/main/data/recomps.js",
];
export const FEED_URLS = ["https://recomphaven.com/feed.xml", "https://recomphaven.com/added.xml"];

const USER_AGENT = "romora-port-discovery (+https://github.com/ensapra/romora)";

/** RecompHaven console keys, as RomM platform slugs. Consoles left out (PC, arcade, phones) have no ROMs to match. */
export const CONSOLES = {
  n64: "n64",
  x360: "xbox360",
  ps1: "psx",
  ps2: "ps2",
  ps3: "ps3",
  ps4: "ps4",
  psp: "psp",
  gamecube: "ngc",
  wii: "wii",
  wiiu: "wiiu",
  switch: "switch",
  xbox: "xbox",
  snes: "snes",
  nes: "nes",
  gb: "gb",
  gbc: "gbc",
  gba: "gba",
  nds: "nds",
  "3ds": "3ds",
  vb: "virtualboy",
  megadrive: "genesis",
  "32x": "sega32",
  dreamcast: "dc",
};

/** Systems RecompHaven says a project runs on, as catalog build platforms. */
export const RUNS_ON = { windows: ["windows-x86_64"], linux: ["linux-x86_64"], macos: ["macos", "macos-aarch64", "macos-x86_64"] };

/** RecompHaven's quality tiers, best first: Definitive, Complete, Playable, Rough, Experimental. */
export const TIERS = ["S", "A", "B", "C", "D"];

/** Only finished or playable projects that RecompHaven rates Playable or better are proposed. */
const STAGES = new Set(["released", "beta"]);
const QUALITY = new Set(["S", "A", "B"]);

/** The catalog `method` for a RecompHaven toolchain, or null when it doesn't say. */
export function methodFor(toolchain, project = "") {
  if (toolchain === "Decompilation") return "decomp";
  if (toolchain === "Reimplementation") return "runtime";
  // Disassemblies rebuild the original cartridge, not a PC game.
  if (toolchain === "Disassembly") return null;
  if (toolchain === "Custom") return /recomp/i.test(project) ? "recomp" : /decomp/i.test(project) ? "decomp" : null;
  return /recomp|rexglue|wiicompiled|wiikit/i.test(toolchain ?? "") ? "recomp" : null;
}

/** The project array from the data file (`window.RECOMPS = [ … ];`, plain JSON inside). */
export function parseRecomps(text) {
  const start = text.indexOf("[", text.indexOf("window.RECOMPS"));
  const end = text.lastIndexOf("]");
  if (start < 0 || end < start) throw new Error("RecompHaven data file has an unexpected shape");
  const data = JSON.parse(text.slice(start, end + 1));
  return Array.isArray(data) ? data.filter((e) => e && typeof e === "object") : [];
}

/** `owner/repo` for a project hosted on GitHub, else null. */
export function githubRepo(url) {
  const m = String(url ?? "").match(/^https:\/\/github\.com\/([^/]+\/[^/#?]+)/);
  return m ? m[1].replace(/\.git$/, "") : null;
}

/** Issues that keep a project out of the catalog or need a person to look at a catalog entry. */
export function concerns(e) {
  const out = [];
  if (e.romFiles) out.push("RecompHaven found what look like game files in its repository or downloads");
  if (e.stage === "abandoned") out.push("RecompHaven lists it as abandoned");
  return out;
}

/** A discovery candidate for a project the catalog could add, or null when it doesn't qualify. */
export function candidate(e) {
  const repo = githubRepo(e.repo);
  const platform = CONSOLES[e.console];
  const method = methodFor(e.toolchain, e.project);
  if (!repo || !platform || !method) return null;
  if (!STAGES.has(e.stage) || !QUALITY.has(e.quality) || concerns(e).length) return null;
  if (!(e.platforms ?? []).some((p) => p === "windows" || p === "linux" || p === "android")) return null;
  return {
    repo,
    platform,
    method,
    game: e.title,
    project: e.project,
    requires: e.requires || `Your own copy of ${e.title}`,
    description: summary(e.summary),
    source: "RecompHaven",
    quality: e.quality,
    stars: Number(e.stars) || 0,
  };
}

/** Best first: RecompHaven's quality tier, then GitHub stars. */
export const byQuality = (a, b) => "SAB".indexOf(a.quality) - "SAB".indexOf(b.quality) || b.stars - a.stars;

/** A short catalog description from a RecompHaven summary: whole sentences, at most 200 characters. */
export function summary(text) {
  const s = String(text ?? "").replace(/\s+/g, " ").trim();
  if (s.length <= 200) return s;
  let out = "";
  for (const sentence of s.match(/[^.!?]+[.!?]+(\s|$)/g) ?? []) {
    if ((out + sentence).trim().length > 200) break;
    out += sentence;
  }
  return out.trim() || `${s.slice(0, 197).replace(/\s+\S*$/, "")}…`;
}

async function get(url) {
  const r = await fetch(url, { headers: { "User-Agent": USER_AGENT }, signal: AbortSignal.timeout(30_000) });
  if (!r.ok) throw new Error(`${url} answered ${r.status}`);
  return r.text();
}

/** Every RecompHaven project, from the site or, failing that, its repository. */
export async function fetchRecompHaven() {
  let last;
  for (const url of DATA_URLS) {
    try {
      return parseRecomps(await get(url));
    } catch (e) {
      last = e;
    }
  }
  throw last;
}

/** The item ids of an RSS feed, newest first. */
export function feedGuids(xml) {
  return [...String(xml).matchAll(/<guid[^>]*>([^<]+)<\/guid>/g)].map((m) => m[1].trim());
}
