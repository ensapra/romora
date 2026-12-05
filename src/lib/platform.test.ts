import { describe, expect, it } from "vitest";
import { initializePlatform, platform } from "./platform.svelte";

describe("platform facade", () => {
  it("uses backend platform info after initialization", async () => {
    const info = {
      os: "android" as const, arch: "aarch64", catalog_id: "android-aarch64",
      capabilities: { window_controls: false, app_updates: "external" as const, storage_folder_selection: false, library_folder_selection: true, managed_app_installation: false, session_completion: "return_to_app" as const },
    };
    await initializePlatform(async () => info);
    expect(platform.info).toEqual(info);
    expect(platform.ready).toBe(true);
  });
});
