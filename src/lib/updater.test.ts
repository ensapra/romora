import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlatformInfo } from "./platform.svelte";
import { platform } from "./platform.svelte";

vi.mock("./api", () => ({ inApp: true }));
vi.mock("./prefs.svelte", () => ({ prefs: { autoInstall: false } }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "1.0.0" }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

import { openUrl } from "@tauri-apps/plugin-opener";
import { checkNow, download, updates } from "./updater.svelte";

function setPlatform(os: PlatformInfo["os"]) {
  platform.info = {
    os,
    arch: "test",
    catalog_id: "test",
    capabilities: {
      window_controls: false,
      app_updates: "external",
      storage_folder_selection: false,
      library_folder_selection: false,
      managed_app_installation: false,
      session_completion: "unavailable",
    },
  };
  platform.ready = true;
  platform.error = null;
}

describe("external updater", () => {
  beforeEach(() => {
    vi.mocked(openUrl).mockClear();
    updates.current = "1.0.0";
    updates.available = null;
    updates.notes = "";
    updates.status = "idle";
    updates.progress = 0;
    updates.error = "";
    updates.lastChecked = null;
  });

  it("offers and opens an APK only on Android", async () => {
    setPlatform("android");
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue({
      ok: true,
      json: async () => ({
        tag_name: "v1.1.0",
        body: "Release notes",
        html_url: "https://github.com/ensapra/romora/releases/tag/v1.1.0",
        assets: [{ name: "romora.apk", browser_download_url: "https://example.test/romora.apk" }],
      }),
    }));

    await checkNow();
    await download();

    expect(updates.available).toBe("1.1.0");
    expect(openUrl).toHaveBeenCalledWith("https://example.test/romora.apk");
  });

  it("opens the release page for external updates on other platforms", async () => {
    setPlatform("linux");
    vi.stubGlobal("fetch", vi.fn().mockResolvedValue({
      ok: true,
      json: async () => ({
        tag_name: "v1.1.0",
        body: "Release notes",
        html_url: "https://github.com/ensapra/romora/releases/tag/v1.1.0",
        assets: [{ name: "romora.apk", browser_download_url: "https://example.test/romora.apk" }],
      }),
    }));

    await checkNow();
    await download();

    expect(updates.available).toBe("1.1.0");
    expect(openUrl).toHaveBeenCalledWith("https://github.com/ensapra/romora/releases/tag/v1.1.0");
  });
});
