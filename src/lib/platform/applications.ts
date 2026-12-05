import { api, openUrl, type Download } from "../api";

export type ExternalInstallResult =
  | { status: "review" | "changed"; download: Download }
  | { status: "opened"; download: Download };

/** Opens Android's system installer only for the exact release the user reviewed. */
export async function openExternalInstaller(
  id: string,
  acceptedSha256: string | null,
  resolve: (id: string) => Promise<Download> = api.resolveDownload,
  open: (url: string) => Promise<void> = openUrl,
): Promise<ExternalInstallResult> {
  const download = await resolve(id);
  if (acceptedSha256 !== null && acceptedSha256 !== download.sha256) {
    return { status: "changed", download };
  }
  if (download.scan.status === "flagged" && acceptedSha256 === null) {
    return { status: "review", download };
  }
  await open(download.url);
  return { status: "opened", download };
}
