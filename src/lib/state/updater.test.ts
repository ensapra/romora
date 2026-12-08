import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlatformInfo } from "$lib/platform/platform.svelte";
import { initializePlatform, platform } from "$lib/platform/platform.svelte";

vi.mock("$lib/api/api", () => ({
  inApp: true,
  downloadApkUpdate: vi.fn(async () => "1.1.0"),
  installApkUpdate: vi.fn(async () => {}),
  onApkUpdateProgress: vi.fn(() => () => {}),
  checkAppUpdate: vi.fn(async () => null),
}));
vi.mock("./prefs.svelte", () => ({ prefs: { autoInstall: false, includeBeta: false } }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "1.0.0" }));

import { downloadApkUpdate, installApkUpdate } from "$lib/api/api";
import { checkNow, download, updates } from "./updater.svelte";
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
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(release("v1.1.0")));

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

  it("offers the stable release to a beta install of the same version", async () => {
    setPlatform("android");
    updates.current = "1.1.0-beta.2";
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(release("v1.1.0")));

    await checkNow();

    expect(updates.available).toBe("1.1.0");
  });

  it("offers a beta only when betas are included", async () => {
    setPlatform("android");
    const list = [{ tag_name: "v1.1.0-beta.1", assets: [{ name: "Romora_1.1.0-beta.1_android_arm64.apk" }] }];
    const fetch = vi.fn(async (url: string) => ({ ok: true, json: async () => (url.endsWith("/latest") ? { tag_name: "v1.0.0", assets: [{ name: "x.apk" }] } : list) }));
    vi.stubGlobal("fetch", fetch);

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
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(release("v1.0.0")));

    await checkNow();
    await download();

    expect(updates.available).toBeNull();
    expect(downloadApkUpdate).not.toHaveBeenCalled();
  });

  it("keeps the downloaded update when Android's installer can't open", async () => {
    setPlatform("android");
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue(release("v1.2.0")));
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

function release(tag_name: string) {
  return {
    ok: true,
    json: async () => ({ tag_name, body: "Release notes", assets: [{ name: `Romora_${tag_name.slice(1)}_android_arm64.apk` }] }),
  };
}
