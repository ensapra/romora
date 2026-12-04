// Checks every catalog entry (ports and emulators) against GitHub: the repo exists, it has a release, and each
// build's `asset` pattern matches exactly one file of that release.
// Usage: node scripts/check-catalog.mjs [--markdown report.md]
// Set GITHUB_TOKEN to avoid the 60 requests/hour anonymous limit.
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parse } from "smol-toml";

const dirs = ["catalog/ports", "catalog/emulators"];
const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN;
const headers = { "User-Agent": "romora-catalog-check", Accept: "application/vnd.github+json" };
if (token) headers.Authorization = `Bearer ${token}`;

const cache = new Map();
async function release(repo, prerelease) {
  const key = `${repo}|${prerelease}`;
  if (!cache.has(key)) {
    const url = prerelease
      ? `https://api.github.com/repos/${repo}/releases?per_page=10`
      : `https://api.github.com/repos/${repo}/releases/latest`;
    cache.set(
      key,
      fetch(url, { headers }).then(async (r) => {
        if (!r.ok) throw new Error(`${repo}: GitHub answered ${r.status}`);
        const data = await r.json();
        const rel = Array.isArray(data) ? data.find((x) => !x.draft) : data;
        if (!rel) throw new Error(`${repo}: no releases`);
        return rel;
      }),
    );
  }
  return cache.get(key);
}

const rows = [];
let failures = 0;
for (const dir of dirs) {
  for (const file of readdirSync(dir).filter((f) => f.endsWith(".toml")).sort()) {
    const path = join(dir, file);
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
      try {
        const rel = await release(repo, !!m.source.prerelease);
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
