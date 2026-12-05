// Keeps Romora up to date on its own.
//
// Desktop (Windows, Linux): the Tauri updater reads latest.json from the newest GitHub
// release, checks the signature inside it, installs and restarts.
// Android: checks the newest GitHub release and downloads its APK. Android then shows its own
// install screen. Installing over the current app only works once every APK is signed with the
// same release key (see docs/FEATURES.md).

import type { Update } from "@tauri-apps/plugin-updater";
import { inApp } from "./api";
import { prefs } from "./prefs.svelte";
import { isAndroid, platform, platformReady } from "./platform.svelte";
import { externalUpdate } from "./platform/updaterProvider";

const EVERY = 6 * 60 * 60 * 1000;

type State = {
  current: string;
  /** Newer version found, if any. */
  available: string | null;
  notes: string;
  /** checking, downloading, ready (desktop: installed on restart), error, or idle. */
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
let externalUpdateUrl = "";

export async function checkNow(): Promise<void> {
  try {
    await platformReady();
    if (!inApp || updates.status === "checking" || updates.status === "downloading") return;
    if (platform.info.capabilities.app_updates === "unavailable") return;
    updates.status = "checking";
    updates.error = "";
    updates.available = null;
    updates.notes = "";
    externalUpdateUrl = "";
    if (!updates.current) updates.current = await (await import("@tauri-apps/api/app")).getVersion();
    if (platform.info.capabilities.app_updates === "external") {
      const release = await externalUpdate(updates.current, isAndroid());
      if (release) {
        updates.available = release.version;
        updates.notes = release.notes;
        externalUpdateUrl = release.url;
      }
    } else {
      const { check } = await import("@tauri-apps/plugin-updater");
      desktopUpdate = await check();
      if (desktopUpdate) {
        updates.available = desktopUpdate.version;
        updates.notes = desktopUpdate.body ?? "";
      }
    }
    updates.status = "idle";
    updates.lastChecked = Date.now();
    if (updates.available && prefs.autoInstall && platform.info.capabilities.app_updates === "in_app") await download();
  } catch (e) {
    updates.status = "error";
    updates.error = String(e);
  }
}

/** Desktop: download in the background, installed by restart(). Android: fetch the APK. */
export async function download(): Promise<void> {
  try {
    await platformReady();
    if (platform.info.capabilities.app_updates === "external") {
      if (!externalUpdateUrl) return;
      const { openUrl } = await import("@tauri-apps/plugin-opener");
      await openUrl(externalUpdateUrl);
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

export async function restart(): Promise<void> {
  await platformReady();
  if (desktopUpdate && updates.status === "ready") await desktopUpdate.install();
  if (platform.info.capabilities.session_completion !== "process_exit") return;
  const { relaunch } = await import("@tauri-apps/plugin-process");
  await relaunch();
}

/** Checks at start and every six hours while the setting is on. */
export function startUpdateChecks(): () => void {
  if (!inApp) return () => {};
  import("@tauri-apps/api/app").then(async (m) => (updates.current ||= await m.getVersion())).catch(() => {});
  if (prefs.autoCheck) void checkNow().catch(() => {});
  const timer = setInterval(() => { if (prefs.autoCheck) void checkNow().catch(() => {}); }, EVERY);
  return () => clearInterval(timer);
}
