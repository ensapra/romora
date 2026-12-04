// Prints the files of the latest GitHub release of each `owner/repo` given, to help write
// `asset` patterns for new catalog entries.
// Usage: node scripts/release-assets.mjs owner/repo [owner/repo ...]
const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN;
const headers = { "User-Agent": "romora-catalog", Accept: "application/vnd.github+json" };
if (token) headers.Authorization = `Bearer ${token}`;

for (const repo of process.argv.slice(2)) {
  const get = (path) => fetch(`https://api.github.com/repos/${repo}/${path}`, { headers });
  let r = await get("releases/latest");
  let rel = r.ok ? await r.json() : null;
  if (!rel) {
    r = await get("releases?per_page=5");
    rel = r.ok ? (await r.json()).find((x) => !x.draft) : null;
  }
  if (!rel) {
    console.log(`${repo}: no releases (${r.status})`);
    continue;
  }
  const info = await (await get("")).json().catch(() => ({}));
  console.log(`${repo} ${rel.tag_name}${rel.prerelease ? " (pre-release)" : ""} ${rel.published_at?.slice(0, 10)} license=${info.license?.spdx_id ?? "-"} archived=${!!info.archived} :: ${info.description ?? ""}`);
  for (const a of rel.assets) console.log(`  ${a.name}`);
}
