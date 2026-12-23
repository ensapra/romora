import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Game } from "$lib/api/api";

const mocks = vi.hoisted(() => ({ playGame: vi.fn() }));
const saves = vi.hoisted(() => ({ settleSaves: vi.fn(), askSaveConversion: vi.fn() }));
vi.mock("$lib/api/api", () => ({ api: mocks }));
vi.mock("$lib/platform/windowControls", () => ({ revealMainWindow: () => {} }));
vi.mock("$lib/input/input.svelte", () => ({ family: () => "xbox" }));
vi.mock("./gameSaves.svelte", () => saves);

const { playGame } = await import("./play.svelte");
const { lib } = await import("./state.svelte");
const game = (id: string) => ({ id, name: id }) as Game;

describe("playGame", () => {
  beforeEach(() => {
    lib.playing = null;
    lib.notice = "";
    mocks.playGame.mockReset().mockResolvedValue(undefined);
    saves.askSaveConversion.mockReset().mockResolvedValue(null);
    saves.settleSaves.mockReset();
  });

  it("starts once when Play is pressed again during the save check", async () => {
    let checked!: (r: { offline: boolean }) => void;
    saves.settleSaves.mockImplementation(() => new Promise((r) => (checked = r)));
    const first = playGame(game("a"));
    await playGame(game("a"));
    expect(lib.notice).toBe("");
    await playGame(game("b"));
    expect(lib.notice).toBe("a is already starting.");
    checked({ offline: false });
    await first;
    expect(saves.settleSaves).toHaveBeenCalledTimes(1);
    expect(mocks.playGame).toHaveBeenCalledTimes(1);
    expect(lib.playing?.id).toBe("a");
  });

  it("can be pressed again after stopping at the saves, or after it failed", async () => {
    saves.settleSaves.mockResolvedValueOnce(null).mockResolvedValue({ offline: false });
    await playGame(game("a"));
    expect(mocks.playGame).not.toHaveBeenCalled();
    mocks.playGame.mockRejectedValueOnce("no emulator");
    await playGame(game("a"));
    expect(lib.playing).toBeNull();
    await playGame(game("a"));
    expect(lib.playing?.id).toBe("a");
  });
});
