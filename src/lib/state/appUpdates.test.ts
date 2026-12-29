import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ appUpdates: vi.fn(), needsReinstall: vi.fn(), installAppVersion: vi.fn(), installedApps: vi.fn(), downloadedAppIcons: vi.fn(), gameSetups: vi.fn(), resumeDownload: vi.fn() }));
const announce = vi.hoisted(() => ({ updates: (_: unknown[]) => {} }));
vi.mock("$lib/api/api", () => ({
  api: mocks,
  inApp: false,
  onAppUpdates: (cb: (list: unknown[]) => void) => ((announce.updates = cb), () => {}),
  onFinished: () => () => {},
}));
vi.mock("./updater.svelte", () => ({ keepChecking: () => () => {} }));
vi.mock("./catalog.svelte", () => ({ catalogItem: (id: string) => ({ name: id.toUpperCase() }) }));

const { appUpdates, checkAppUpdates, startAppUpdateChecks, updateApp } = await import("./appUpdates.svelte");
const { askAboutClash } = await import("./installs.svelte");
const { lib } = await import("./state.svelte");

const update = (id: string, latest: string) => ({ id, latest, current: "v1", channel: "stable" as const, declined: false });
const installed = ["mgba", "ares"].map((id) => ({ id, version: "v1", file: "", path: "" }));

beforeEach(() => {
  for (const m of Object.values(mocks)) m.mockReset().mockResolvedValue([]);
  mocks.installedApps.mockResolvedValue(installed);
  lib.apps = installed;
  lib.reinstalls = [];
});

describe("checkAppUpdates", () => {
  it("drops an answer older than the newest one", async () => {
    let answer!: (list: unknown[]) => void;
    mocks.appUpdates.mockImplementationOnce(() => new Promise((r) => (answer = r)));
    const slow = checkAppUpdates();
    mocks.appUpdates.mockResolvedValue([update("mgba", "v3")]);
    await checkAppUpdates();
    answer([update("mgba", "v2")]);
    await slow;
    expect(appUpdates().map((u) => u.latest)).toEqual(["v3"]);
  });

  it("drops an answer older than what the core announced", async () => {
    startAppUpdateChecks();
    let answer!: (list: unknown[]) => void;
    mocks.appUpdates.mockImplementationOnce(() => new Promise((r) => (answer = r)));
    const slow = checkAppUpdates();
    announce.updates([]);
    answer([update("mgba", "v2")]);
    await slow;
    expect(appUpdates()).toEqual([]);
  });
});

describe("updateApp", () => {
  it("asks about each copy from elsewhere instead of failing to update it", async () => {
    mocks.needsReinstall.mockResolvedValue(true);
    await Promise.all([updateApp(update("mgba", "v2")), updateApp(update("ares", "v2"))]);
    expect(mocks.installAppVersion).not.toHaveBeenCalled();
    expect(lib.reinstalls.map((r) => r.name)).toEqual(["MGBA", "ARES"]);
    // Pressed again while its question waits: still one question each.
    await updateApp(update("mgba", "v3"));
    expect(lib.reinstalls.map((r) => r.id)).toEqual(["mgba", "ares"]);
    await lib.reinstalls[0].install();
    expect(mocks.installAppVersion).toHaveBeenCalledExactlyOnceWith("mgba", "v3");
  });

  it("updates Romora's own copy at once", async () => {
    mocks.needsReinstall.mockResolvedValue(false);
    await updateApp(update("mgba", "v2"));
    expect(mocks.installAppVersion).toHaveBeenCalledWith("mgba", "v2");
    expect(lib.reinstalls).toEqual([]);
  });
});

describe("askAboutClash", () => {
  it("asks once about a copy the download can't replace, then goes on with that download", async () => {
    askAboutClash("app:mgba");
    askAboutClash("app:mgba");
    expect(lib.reinstalls.map(({ id, name, clash }) => ({ id, name, clash }))).toEqual([{ id: "mgba", name: "MGBA", clash: true }]);
    expect(mocks.resumeDownload).not.toHaveBeenCalled();
    await lib.reinstalls[0].install();
    expect(mocks.resumeDownload).toHaveBeenCalledExactlyOnceWith("app:mgba");
  });
});
