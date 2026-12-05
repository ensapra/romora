import { describe, expect, it, vi } from "vitest";
import { initializePlatform, platform, platformReady } from "./platform.svelte";

describe("platform facade", () => {
  it("shares concurrent initialization and allows retry after a failure", async () => {
    const info = {
      os: "android" as const, arch: "aarch64", catalog_id: "android-aarch64",
      capabilities: { window_controls: false, app_updates: "external" as const, storage_folder_selection: false, library_folder_selection: true, managed_app_installation: false, session_completion: "return_to_app" as const },
    };
    await expect(initializePlatform(async () => { throw new Error("bridge unavailable"); })).rejects.toThrow("bridge unavailable");
    expect(platform.ready).toBe(false);
    expect(platform.error).toBe("bridge unavailable");
    await expect(platformReady()).rejects.toThrow("bridge unavailable");

    let resolve!: (value: typeof info) => void;
    const load = vi.fn(() => new Promise<typeof info>((done) => { resolve = done; }));
    const first = initializePlatform(load);
    const second = initializePlatform(async () => { throw new Error("must not be called"); });
    expect(second).toBe(first);
    await Promise.resolve();
    expect(load).toHaveBeenCalledTimes(1);
    resolve(info);
    await Promise.all([first, second]);
    expect(platform.info).toEqual(info);
    expect(platform.ready).toBe(true);
    expect(platform.error).toBeNull();
    await expect(platformReady()).resolves.toBeUndefined();
  });
});
