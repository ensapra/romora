import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

/** Looks for a newer release on GitHub. Returns null when up to date or unsupported (mobile, dev). */
export async function findUpdate(): Promise<Update | null> {
  try {
    return await check();
  } catch {
    // No updater on this platform, offline, or no release published yet.
    return null;
  }
}

export async function installAndRestart(update: Update): Promise<void> {
  await update.downloadAndInstall();
  await relaunch();
}
