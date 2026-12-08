const REPO = "ensapra/romora";
type Release = { tag_name: string; body?: string | null; assets: { name: string }[] };

/** Whether version `a` is newer than `b`. A stable release is newer than a beta of the same
 *  version (0.1.37 > 0.1.37-beta.1), so a beta install is offered the stable release. */
function newer(a: string, b: string): boolean {
  const [ca, preA] = a.replace(/^v/, "").split(/-(.*)/);
  const [cb, preB] = b.replace(/^v/, "").split(/-(.*)/);
  const pa = ca.split(".").map(Number);
  const pb = cb.split(".").map(Number);
  for (let i = 0; i < 3; i++) if ((pa[i] || 0) !== (pb[i] || 0)) return (pa[i] || 0) > (pb[i] || 0);
  return !preA && !!preB;
}

/** Android: the newest release, when it is newer than `current` and has an APK. */
export async function latestApk(current: string): Promise<{ version: string; notes: string } | null> {
  const response = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`);
  if (!response.ok) throw new Error(`GitHub answered ${response.status}`);
  const release = await response.json() as Release;
  if (!release.assets.some((item) => item.name.endsWith(".apk")) || !newer(release.tag_name, current)) return null;
  return { version: release.tag_name.replace(/^v/, ""), notes: release.body ?? "" };
}
