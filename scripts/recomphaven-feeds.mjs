// Prints a fingerprint of RecompHaven's two RSS feeds (new releases, newly added projects).
// Port discovery runs only when it changes, so a quiet day costs two small requests.
// Usage: node scripts/recomphaven-feeds.mjs
import { createHash } from "node:crypto";
import { FEED_URLS, feedGuids } from "./lib/recomphaven.mjs";

const ids = [];
for (const url of FEED_URLS) {
  const r = await fetch(url, { headers: { "User-Agent": "romora-port-discovery (+https://github.com/ensapra/romora)" }, signal: AbortSignal.timeout(30_000) });
  if (!r.ok) throw new Error(`${url} answered ${r.status}`);
  ids.push(...feedGuids(await r.text()));
}
console.log(createHash("sha256").update(ids.join("\n")).digest("hex").slice(0, 16));
