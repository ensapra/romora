import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Game } from "$lib/api/api";

const mocks = vi.hoisted(() => ({ removeGame: vi.fn(), uninstallApp: vi.fn(), installedApps: vi.fn(), downloadedAppIcons: vi.fn(), gameSetups: vi.fn() }));
vi.mock("$lib/api/api", () => ({ api: mocks, inApp: false }));
vi.mock("./catalog.svelte", () => ({ catalogItem: (id: string) => ({ name: id.toUpperCase() }) }));

const { removeGame } = await import("./removal.svelte");
const { lib } = await import("./state.svelte");

describe("removing a game whose emulator still holds saves", () => {
  beforeEach(() => {
    for (const m of Object.values(mocks)) m.mockReset();
    mocks.installedApps.mockResolvedValue([]);
    mocks.downloadedAppIcons.mockResolvedValue({});
    mocks.gameSetups.mockResolvedValue({});
    mocks.removeGame.mockResolvedValue({ rom: true, app: null, would_lose: { app: "mgba", why: "too large" } });
    mocks.uninstallApp.mockResolvedValue({ state: "gone" });
  });

  for (const yes of [true, false])
    it(yes ? "uninstalls it once the player says so" : "keeps it otherwise", async () => {
      const done = removeGame({ id: "a", name: "A" } as Game);
      await vi.waitFor(() => expect(lib.uninstallAnyway).toMatchObject({ name: "MGBA", why: "too large" }));
      expect(mocks.uninstallApp).not.toHaveBeenCalled();
      lib.uninstallAnyway!.answer(yes);
      await done;
      expect(lib.uninstallAnyway).toBeNull();
      expect(mocks.uninstallApp.mock.calls).toEqual(yes ? [["mgba", true]] : []);
    });
});
