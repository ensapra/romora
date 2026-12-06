// The latest GitHub release of a repo, as the app picks it: `releases/latest`, or the newest
// non-draft release when the catalog entry allows prereleases. Cached per run. With `forge` (a
// catalog entry's `source.forge` host) it asks that Forgejo or Gitea server instead: its
// releases API has the same shape as GitHub's.
// Set GITHUB_TOKEN to avoid the 60 requests/hour anonymous limit.

const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN;
const headers = { "User-Agent": "romora-catalog-tools", Accept: "application/vnd.github+json" };
if (token) headers.Authorization = `Bearer ${token}`;

const cache = new Map();

export function release(repo, prerelease, forge) {
  const key = `${forge ?? ""}|${repo}|${prerelease}`;
  if (!cache.has(key)) {
    const base = forge ? `https://${forge}/api/v1/repos/${repo}` : `https://api.github.com/repos/${repo}`;
    const url = prerelease ? `${base}/releases?${forge ? "limit" : "per_page"}=10` : `${base}/releases/latest`;
    // The GitHub token is only for GitHub.
    const init = forge ? { headers: { "User-Agent": headers["User-Agent"], Accept: "application/json" } } : { headers };
    cache.set(
      key,
      fetch(url, init).then(async (r) => {
        if (!r.ok) throw new Error(`${repo}: ${forge ?? "GitHub"} answered ${r.status}`);
        const data = await r.json();
        const rel = Array.isArray(data) ? data.find((x) => !x.draft) : data;
        if (!rel) throw new Error(`${repo}: no releases`);
        return rel;
      }),
    );
  }
  return cache.get(key);
}

/**
 * The file a catalog build downloads from `rel`, shaped like a GitHub release asset: the one
 * file `asset` matches, or for a build with `url` (published outside the release) that URL with
 * `{version}` filled in, its size read with a HEAD request. Throws when there is no such file.
 */
export async function buildAsset(rel, build) {
  if (build.url) {
    const url = build.url.replaceAll("{version}", rel.tag_name.replace(/^v/, ""));
    const r = await fetch(url, { method: "HEAD", redirect: "follow", signal: AbortSignal.timeout(30_000) });
    if (!r.ok) throw new Error(`${url} answered ${r.status}`);
    return { name: url.split("/").pop(), browser_download_url: url, size: Number(r.headers.get("content-length") ?? 0) };
  }
  const re = new RegExp(build.asset);
  const hits = rel.assets.filter((a) => re.test(a.name));
  if (hits.length !== 1) {
    const what = hits.length
      ? `matches ${hits.length} files: ${hits.map((h) => h.name).join(", ")}`
      : `matches no file (files: ${rel.assets.map((a) => a.name).join(", ") || "none"})`;
    throw new Error(`${rel.tag_name}: \`${build.asset}\` ${what}`);
  }
  return hits[0];
}
