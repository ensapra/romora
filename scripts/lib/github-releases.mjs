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
