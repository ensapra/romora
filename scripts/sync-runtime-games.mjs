// Refreshes the [[games]] list of the catalog's multi-game Android runtimes (lib/native-runtimes.mjs)
// from each project's own list of supported games. Only the part of the file between the
// "# BEGIN games" and "# END games" lines is rewritten. The entry's first game keeps its console,
// so the file stays in its console folder.
//
// Usage: node scripts/sync-runtime-games.mjs [--markdown report.md]   (appends a line per change)
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { basename } from "node:path";
import { PORTS, manifests } from "./lib/catalog.mjs";
import { RUNTIMES } from "./lib/native-runtimes.mjs";

const tomlString = (s) => JSON.stringify(s);

/** `text` with the games between its markers replaced, or null when it has no markers. */
export function withGames(text, games) {
  const start = text.indexOf("# BEGIN games\n");
  const end = text.indexOf("# END games");
  if (start < 0 || end < start) return null;
  const block = games.map((g) => `[[games]]\nplatform = ${tomlString(g.platform)}\ntitle = ${tomlString(g.title)}\n`).join("\n");
  return text.slice(0, start + "# BEGIN games\n".length) + block + text.slice(end);
}

const md = process.argv.indexOf("--markdown");
const notes = [];
for (const path of manifests(PORTS)) {
  const id = basename(path, ".toml");
  if (!RUNTIMES[id]) continue;
  const text = readFileSync(path, "utf8");
  const first = text.match(/# BEGIN games\n\[\[games\]\]\nplatform = "([^"]+)"/)?.[1];
  let games;
  try {
    games = await RUNTIMES[id]();
  } catch (err) {
    console.log(`${id}: its games list is unavailable, left as it is: ${err.message}`);
    continue;
  }
  // No duplicates; the file's console first, then by title.
  const seen = new Set();
  games = games
    .filter((g) => !seen.has(`${g.platform}|${g.title.toLowerCase()}`) && seen.add(`${g.platform}|${g.title.toLowerCase()}`))
    .sort((a, b) => (a.platform === first ? 0 : 1) - (b.platform === first ? 0 : 1) || a.title.localeCompare(b.title));
  if (!games.length || (first && games[0].platform !== first)) {
    console.log(`${id}: the list came back empty or without a ${first} game, left as it is.`);
    continue;
  }
  const next = withGames(text, games);
  if (!next || next === text) {
    console.log(`${id}: ${games.length} games, unchanged.`);
    continue;
  }
  writeFileSync(path, next);
  console.log(`${id}: now ${games.length} games.`);
  notes.push(`- **${id}**: games list refreshed from the project's own list (${games.length} games).`);
}
if (md > 0 && notes.length) appendFileSync(process.argv[md + 1], `\n### Multi-game Android runtimes\n\n${notes.join("\n")}\n`);
