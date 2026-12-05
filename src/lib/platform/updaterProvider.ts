const REPO = "ensapra/romora";
type Release = { tag_name: string; body?: string | null; html_url?: string; assets: { name: string; browser_download_url: string }[] };

function newer(a: string, b: string): boolean {
  const pa = a.replace(/^v/, "").split(/[.-]/).map(Number);
  const pb = b.replace(/^v/, "").split(/[.-]/).map(Number);
  for (let i = 0; i < 3; i++) if ((pa[i] || 0) !== (pb[i] || 0)) return (pa[i] || 0) > (pb[i] || 0);
  return false;
}

/** Android uses the APK asset directly; other external-update hosts link to the release page. */
export async function externalUpdate(current: string, android: boolean): Promise<{ version: string; notes: string; url: string } | null> {
  const response = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`);
  if (!response.ok) throw new Error(`GitHub answered ${response.status}`);
  const release = await response.json() as Release;
  const asset = android ? release.assets.find((item) => item.name.endsWith(".apk")) : null;
  const url = android ? asset?.browser_download_url : release.html_url;
  if (!url || !newer(release.tag_name, current)) return null;
  return { version: release.tag_name.replace(/^v/, ""), notes: release.body ?? "", url };
}
