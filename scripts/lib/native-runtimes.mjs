// Android apps that run many Switch and Switch 2 games natively from the player's own dump
// (Peanuts Native, Banana Native). Each is one port entry whose [[games]] list follows the
// project's own list of supported games, read here.

const UA = { "User-Agent": "romora-port-discovery" };

/** A Switch title id's console: Switch 2 ids start with 04, Switch ids with 01. */
export const consoleOfTitleId = (id) => (/^04/i.test(id) ? "switch-2" : "switch");

/** Peanuts Native's games, from the JSON file its CI writes (peanuts/games.json). */
export function peanutsGames(data) {
  return (Array.isArray(data?.games) ? data.games : [])
    .filter((g) => typeof g?.name === "string" && /^[0-9a-f]{16}$/i.test(g.title_id ?? ""))
    .map((g) => ({ platform: consoleOfTitleId(g.title_id), title: g.name.trim() }));
}

/** Banana Native's games, from its README's Games table: rows like "| Name (`0400…`) | version | Supported | notes |". */
export function bananaGames(readme) {
  const out = [];
  for (const line of String(readme ?? "").split("\n")) {
    const m = line.match(/^\|\s*(.+?)\s*\(`([0-9A-Fa-f]{16})`\)\s*\|[^|]*\|\s*(Supported|Experimental)\s*\|/);
    if (m) out.push({ platform: consoleOfTitleId(m[2]), title: m[1].trim() });
  }
  return out;
}

async function text(url) {
  const r = await fetch(url, { headers: UA });
  if (!r.ok) throw new Error(`${url} answered ${r.status}`);
  return r.text();
}

/** Catalog port id → how to read its current games. */
export const RUNTIMES = {
  "peanuts-native": async () =>
    peanutsGames(JSON.parse(await text("https://raw.githubusercontent.com/igawa6/peanuts-native/HEAD/peanuts/games.json"))),
  "banana-native": async () =>
    bananaGames(await text("https://git.eden-emu.dev/Wick3dPhant0m/BananaNative/raw/branch/HEAD/README.md")),
};
