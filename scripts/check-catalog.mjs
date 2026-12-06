// Checks every catalog entry (ports and emulators) against GitHub (or its `source.forge` server): the repo exists, it has a release, and each
// build's `asset` pattern matches exactly one file of that release.
// Usage: node scripts/check-catalog.mjs [--markdown report.md]
// The deep checks (download, unpack, start, Android app ids) are in src-tauri/src/catalog_verify.
// Set GITHUB_TOKEN to avoid the 60 requests/hour anonymous limit.
import { readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { parse } from "smol-toml";
import { release } from "./lib/github-releases.mjs";
import { EMULATORS, PORTS, consoleOf, manifests, portPath } from "./lib/catalog.mjs";

const dirs = [PORTS, EMULATORS];
const rows = [];
let failures = 0;
for (const dir of dirs) {
  for (const path of manifests(dir)) {
    const file = basename(path);
    let m;
    try {
      m = parse(readFileSync(path, "utf8"));
    } catch (e) {
      rows.push({ id: file, platform: "-", status: "FAIL", detail: `invalid TOML: ${e.message}` });
      failures++;
      continue;
    }
    if (`${m.id}.toml` !== file) {
      rows.push({ id: m.id, platform: "-", status: "FAIL", detail: `file name must be ${m.id}.toml` });
      failures++;
    }
    if (dir === PORTS ? path !== portPath(m.id, consoleOf(m)) : dirname(path) !== dir) {
      // Ports go in their first game's console folder (RomM platform slug); emulators stay flat.
      const want = dir === PORTS ? portPath(m.id, consoleOf(m)) : join(dir, `${m.id}.toml`);
      rows.push({ id: m.id, platform: "-", status: "FAIL", detail: `move to ${want}` });
      failures++;
    }
    if (m.art) {
      // The picture on the port's Store tile, read straight from its repository.
      const url = `https://raw.githubusercontent.com/${m.source.github}/HEAD/${m.art.split("/").map(encodeURIComponent).join("/")}`;
      const r = await fetch(url, { method: "HEAD", signal: AbortSignal.timeout(15_000) }).catch(() => null);
      const type = r?.headers.get("content-type") ?? "";
      const ok = !!r?.ok && type.startsWith("image/");
      // Art is optional and the app copes without it: only a wrong path fails, not a network hiccup.
      const status = ok ? "ok" : r ? "FAIL" : "warn";
      rows.push({ id: m.id, platform: "art", status, detail: ok ? m.art : `${m.art}: ${r ? `${r.status} ${type}` : "unreachable"}` });
      if (status === "FAIL") failures++;
    }
    for (const b of m.builds ?? []) {
      const repo = b.github ?? m.source.github;
      const forge = b.github ? undefined : m.source.forge;
      try {
        const rel = await release(repo, !!m.source.prerelease, forge);
        const re = new RegExp(b.asset);
        const hits = rel.assets.filter((a) => re.test(a.name));
        if (hits.length === 1) {
          rows.push({ id: m.id, platform: b.platform, status: "ok", detail: `${rel.tag_name}: ${hits[0].name}` });
        } else {
          failures++;
          const what = hits.length
            ? `matches ${hits.length} files: ${hits.map((h) => h.name).join(", ")}`
            : `matches no file (files: ${rel.assets.map((a) => a.name).join(", ") || "none"})`;
          rows.push({ id: m.id, platform: b.platform, status: "FAIL", detail: `${rel.tag_name}: \`${b.asset}\` ${what}` });
        }
      } catch (e) {
        failures++;
        rows.push({ id: m.id, platform: b.platform, status: "FAIL", detail: e.message });
      }
    }
  }
}

for (const r of rows) console.log(`${r.status.padEnd(4)} ${r.id.padEnd(20)} ${r.platform.padEnd(15)} ${r.detail}`);
console.log(`\n${rows.length - failures} ok, ${failures} failing`);

const mdIndex = process.argv.indexOf("--markdown");
if (mdIndex > 0) {
  const lines = [
    `${failures} catalog ${failures === 1 ? "entry no longer matches" : "entries no longer match"} their latest GitHub release.`,
    "",
    "| Entry | Platform | Problem |",
    "| --- | --- | --- |",
    ...rows.filter((r) => r.status === "FAIL").map((r) => `| ${r.id} | ${r.platform} | ${r.detail.replace(/\|/g, "\\|")} |`),
    "",
    "Fix the `asset` pattern in the entry's file under `catalog/`, or remove the build if the project stopped publishing it.",
  ];
  writeFileSync(process.argv[mdIndex + 1], lines.join("\n") + "\n");
}
process.exit(failures ? 1 : 0);
