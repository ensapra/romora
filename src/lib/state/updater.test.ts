import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlatformInfo } from "$lib/platform/platform.svelte";
import { initializePlatform, platform } from "$lib/platform/platform.svelte";

vi.mock("$lib/api/api", () => ({
  inApp: true,
  downloadApkUpdate: vi.fn(async () => "1.1.0"),
  installApkUpdate: vi.fn(async () => {}),
  onApkUpdateProgress: vi.fn(() => () => {}),
  checkAppUpdate: vi.fn(async () => null),
  checkApkUpdate: vi.fn(async () => null),
}));
vi.mock("./prefs.svelte", () => ({ prefs: { autoInstall: false, includeBeta: false } }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "1.0.0" }));

import { checkApkUpdate, downloadApkUpdate, installApkUpdate } from "$lib/api/api";
import { checkNow, download, startUpdateChecks, updates } from "./updater.svelte";
import { prefs } from "./prefs.svelte";

function setPlatform(os: PlatformInfo["os"]) {
  platform.info = {
    os,
    arch: "test",
    catalog_id: "test",
    capabilities: {
      window_controls: false,
      app_updates: "apk",
      storage_folder_selection: false,
      library_folder_selection: false,
      managed_app_installation: false,
      session_completion: "unavailable",
    },
  };
  platform.ready = true;
  platform.error = null;
}

describe("Android APK updater", () => {
  beforeEach(() => {
    vi.mocked(downloadApkUpdate).mockClear();
    vi.mocked(installApkUpdate).mockClear();
    updates.current = "1.0.0";
    updates.available = null;
    updates.notes = "";
    updates.status = "idle";
    updates.progress = 0;
    updates.error = "";
    updates.lastChecked = null;
    prefs.includeBeta = false;
  });

  it("surfaces platform initialization failures without rejecting background checks", async () => {
    await expect(initializePlatform(async () => { throw new Error("bridge unavailable"); })).rejects.toThrow("bridge unavailable");

    await expect(checkNow()).resolves.toBeUndefined();
    expect(updates.status).toBe("error");
    expect(updates.error).toContain("bridge unavailable");
  });

  it("downloads the APK in the app and opens Android's installer", async () => {
    setPlatform("android");
    vi.mocked(checkApkUpdate).mockResolvedValue(release("1.1.0"));

    await checkNow();
    expect(updates.available).toBe("1.1.0");
    await download();

    expect(downloadApkUpdate).toHaveBeenCalledTimes(1);
    expect(installApkUpdate).toHaveBeenCalledWith("1.1.0");
    expect(updates.status).toBe("ready");

    // Reopening the installer does not download again.
    await download();
    expect(downloadApkUpdate).toHaveBeenCalledTimes(1);
    expect(installApkUpdate).toHaveBeenCalledTimes(2);
  });

  it("offers a beta only when betas are included", async () => {
    setPlatform("android");
    vi.mocked(checkApkUpdate).mockImplementation(async (beta) => (beta ? release("1.1.0-beta.1") : null));

    await checkNow();
    expect(updates.available).toBeNull();

    prefs.includeBeta = true;
    await checkNow();
    expect(updates.available).toBe("1.1.0-beta.1");
    await download({ install: false });
    expect(downloadApkUpdate).toHaveBeenCalledWith(true);
  });

  it("does not offer an update when no newer APK is published", async () => {
    setPlatform("android");
    vi.mocked(checkApkUpdate).mockResolvedValue(null);

    await checkNow();
    await download();

    expect(updates.available).toBeNull();
    expect(downloadApkUpdate).not.toHaveBeenCalled();
  });

  it("keeps the downloaded update when Android's installer can't open", async () => {
    setPlatform("android");
    vi.mocked(checkApkUpdate).mockResolvedValue(release("1.2.0"));
    vi.mocked(downloadApkUpdate).mockResolvedValueOnce("1.2.0");
    vi.mocked(installApkUpdate).mockRejectedValueOnce("Allow Romora to install unknown apps");

    await checkNow();
    await download();

    expect(updates.status).toBe("error");
    expect(updates.error).toContain("unknown apps");
    await download();
    expect(downloadApkUpdate).toHaveBeenCalledTimes(1);
    expect(installApkUpdate).toHaveBeenLastCalledWith("1.2.0");
  });
});

function release(version: string) {
  return { version, notes: "Release notes" };
}

describe("update checks when Romora comes to the front", () => {
  it("checks on focus or when shown again, skips flapping and keeps a downloaded update", async () => {
    vi.useFakeTimers();
    const doc = Object.assign(new EventTarget(), { visibilityState: "visible" });
    const win = new EventTarget();
    vi.stubGlobal("document", doc);
    vi.stubGlobal("window", win);
    setPlatform("android");
    Object.assign(prefs, { autoCheck: true });
    Object.assign(updates, { status: "idle", available: null });
    const checks = vi.mocked(checkApkUpdate);
    checks.mockReset();
    checks.mockResolvedValue(null);
    const settle = () => vi.advanceTimersByTimeAsync(0);

    const stop = startUpdateChecks();
    await settle();
    expect(checks).toHaveBeenCalledTimes(1); // at start

    win.dispatchEvent(new Event("focus"));
    await settle();
    expect(checks).toHaveBeenCalledTimes(1); // too soon after the last check

    await vi.advanceTimersByTimeAsync(61_000);
    doc.visibilityState = "hidden";
    doc.dispatchEvent(new Event("visibilitychange"));
    await settle();
    expect(checks).toHaveBeenCalledTimes(1); // sent to the back

    doc.visibilityState = "visible";
    doc.dispatchEvent(new Event("visibilitychange"));
    win.dispatchEvent(new Event("focus"));
    await settle();
    expect(checks).toHaveBeenCalledTimes(2); // back to the front, once

    await vi.advanceTimersByTimeAsync(61_000);
    updates.status = "ready";
    win.dispatchEvent(new Event("focus"));
    await settle();
    expect(checks).toHaveBeenCalledTimes(2); // a downloaded update is kept

    updates.status = "idle";
    Object.assign(prefs, { autoCheck: false });
    win.dispatchEvent(new Event("focus"));
    await settle();
    expect(checks).toHaveBeenCalledTimes(2); // setting off

    stop();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });
});
