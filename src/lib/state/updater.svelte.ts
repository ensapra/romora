// Keeps Romora up to date on its own.
//
// Desktop (Windows, Linux): the Tauri updater reads latest.json from the newest GitHub
// release, checks the signature inside it, installs and restarts.
// With "Include betas", pre-releases count as the newest release too (desktop and Android).
// Android: Romora downloads the newest release's APK itself (checksum and signing key checked in
// Rust, src-tauri/src/apk_update.rs) and opens Android's install screen, where the player taps
// Update. Android only accepts it when every release is signed with the same key.

import type { Update } from "@tauri-apps/plugin-updater";
import { checkApkUpdate, checkAppUpdate, downloadApkUpdate, inApp, installApkUpdate, onApkUpdateProgress } from "$lib/api/api";
import { prefs } from "./prefs.svelte";
import { platform, platformReady } from "$lib/platform/platform.svelte";

const EVERY = 6 * 60 * 60 * 1000;

type State = {
  current: string;
  /** Newer version found, if any. */
  available: string | null;
  notes: string;
  /** checking, downloading, ready (desktop: installed on restart; Android: APK downloaded), error, or idle. */
  status: "idle" | "checking" | "downloading" | "ready" | "error";
  progress: number;
  error: string;
  lastChecked: number | null;
};

export const updates = $state<State>({
  current: "",
  available: null,
  notes: "",
  status: "idle",
  progress: 0,
  error: "",
  lastChecked: null,
});

let desktopUpdate: Update | null = null;
/** Android: the version whose APK is downloaded and waiting for Android's installer. */
let apkReady = "";

/** Desktop: like the updater plugin's check(), but with `prerelease` betas are offered too (Rust picks the endpoint). */
async function checkDesktop(prerelease: boolean): Promise<Update | null> {
  const { Update } = await import("@tauri-apps/plugin-updater");
  const metadata = await checkAppUpdate(prerelease);
  return metadata ? new Update(metadata) : null;
}

export async function checkNow(): Promise<void> {
  try {
    await platformReady();
    if (!inApp || updates.status === "checking" || updates.status === "downloading") return;
    if (platform.info.capabilities.app_updates === "unavailable") return;
    updates.status = "checking";
    updates.error = "";
    updates.available = null;
    updates.notes = "";
    if (!updates.current) updates.current = await (await import("@tauri-apps/api/app")).getVersion();
    if (platform.info.capabilities.app_updates === "apk") {
      const release = await checkApkUpdate(prefs.includeBeta);
      if (release) {
        updates.available = release.version;
        updates.notes = release.notes;
      }
    } else {
      desktopUpdate = await checkDesktop(prefs.includeBeta);
      if (desktopUpdate) {
        updates.available = desktopUpdate.version;
        updates.notes = desktopUpdate.body ?? "";
      }
    }
    updates.status = updates.available && updates.available === apkReady ? "ready" : "idle";
    updates.lastChecked = Date.now();
    // In the background Android's install screen is not opened; the player taps Install.
    if (updates.available && prefs.autoInstall && updates.status === "idle") await download({ install: false });
  } catch (e) {
    updates.status = "error";
    updates.error = String(e);
  }
}

/**
 * Desktop: download in the background, installed by restart(). Android: download the APK, then
 * (unless `install` is false) open Android's install screen right away.
 */
export async function download({ install = true }: { install?: boolean } = {}): Promise<void> {
  try {
    await platformReady();
    if (platform.info.capabilities.app_updates === "apk") {
      if (!updates.available || updates.status === "downloading") return;
      if (apkReady !== updates.available) {
        updates.status = "downloading";
        updates.progress = 0;
        const stop = onApkUpdateProgress((p) => { updates.progress = p.total ? p.received / p.total : 0; });
        try {
          apkReady = await downloadApkUpdate(prefs.includeBeta);
        } finally {
          stop();
        }
        updates.available = apkReady;
      }
      updates.status = "ready";
      updates.error = "";
      if (install) await installApkUpdate(apkReady);
      return;
    }
    if (!desktopUpdate || updates.status === "downloading" || updates.status === "ready") return;
    updates.status = "downloading";
    updates.progress = 0;
    let total = 0;
    let got = 0;
    // Download only: on Windows installing closes the app, so that waits for "Restart now".
    await desktopUpdate.download((e) => {
      if (e.event === "Started") total = e.data.contentLength ?? 0;
      if (e.event === "Progress") {
        got += e.data.chunkLength;
        updates.progress = total ? got / total : 0;
      }
    });
    updates.status = "ready";
  } catch (e) {
    updates.status = "error";
    updates.error = String(e);
  }
}

/** Desktop: install and restart. Android: open the install screen for the downloaded APK. */
export async function restart(): Promise<void> {
  await platformReady();
  if (platform.info.capabilities.app_updates === "apk") return download();
  if (desktopUpdate && updates.status === "ready") await desktopUpdate.install();
  if (platform.info.capabilities.session_completion !== "process_exit") return;
  const { relaunch } = await import("@tauri-apps/plugin-process");
  await relaunch();
}

/** Foreground checks closer together than this are skipped (focus can flap, and each check asks GitHub). */
const FOREGROUND_GAP = 60 * 1000;

/** Calls `check` now, every six hours and whenever Romora comes back to the front. */
export function keepChecking(check: () => void): () => void {
  let lastForeground = 0;
  // Brought to the front: shown again (Android resume, desktop restore) or the window takes focus.
  const onFront = () => {
    if (document.visibilityState !== "visible" || Date.now() - lastForeground < FOREGROUND_GAP) return;
    lastForeground = Date.now();
    check();
  };
  check();
  lastForeground = Date.now();
  const timer = setInterval(check, EVERY);
  document.addEventListener("visibilitychange", onFront);
  window.addEventListener("focus", onFront);
  return () => {
    clearInterval(timer);
    document.removeEventListener("visibilitychange", onFront);
    window.removeEventListener("focus", onFront);
  };
}

/** Looks for a newer Romora for as long as it runs, while the setting is on. */
export function startUpdateChecks(): () => void {
  if (!inApp) return () => {};
  import("@tauri-apps/api/app").then(async (m) => (updates.current ||= await m.getVersion())).catch(() => {});
  // A downloaded update is kept: checking again would drop it and download it once more.
  return keepChecking(() => { if (prefs.autoCheck && updates.status !== "ready") void checkNow().catch(() => {}); });
}
