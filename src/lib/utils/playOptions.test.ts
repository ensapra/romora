import { describe, expect, it } from "vitest";
import type { PlayOption, Support } from "$lib/api/api";
import { firstOptions, playStatus, recommendForSave } from "./playOptions";

const full: Support = { install: true, launch: "direct", configure: true, saves: true, notes: [] };
const way = (support: Partial<Support> = {}, extra: Partial<PlayOption> = {}): PlayOption => ({
  id: "x",
  name: "Emu",
  kind: "emulator",
  recommended: false,
  favourite: false,
  saves: { state: "synced" },
  support: { ...full, ...support },
  ...extra,
});

describe("ways to play ordering", () => {
  it("puts favourites first, then green ticks, then warnings before truncating the list", () => {
    const options = [
      way({}, { id: "dusklight", recommended: true }),
      way({ launch: "program" }, { id: "tpvr", favourite: true }),
      way({}, { id: "retroarch" }),
      way({}, { id: "local", saves: { state: "not_synced", reason: "Local only" } }),
      way({}, { id: "another-green" }),
    ];
    const sorted = recommendForSave(options, null);
    expect(sorted.map((o) => o.id)).toEqual(["tpvr", "dusklight", "retroarch", "another-green", "local"]);
    expect(firstOptions(sorted, false, null).map((o) => o.id)).toEqual(["tpvr", "dusklight", "retroarch", "another-green"]);
    expect(options.map((o) => o.id)).toEqual(["dusklight", "tpvr", "retroarch", "local", "another-green"]);
    expect(recommendForSave(options, undefined)).toEqual(sorted);
    expect(recommendForSave(options, { file: null, options: {} })).toEqual(sorted);
  });

  it("keeps favourites ahead of green ticks when a current save exists", () => {
    const options = [
      way({ launch: "program" }, { id: "program", recommended: true, favourite: true }),
      way({}, { id: "new" }),
      way({}, { id: "unknown" }),
      way({}, { id: "converts" }),
      way({}, { id: "works" }),
    ];
    const compat = {
      file: "game.srm",
      options: { program: "works", new: "new", unknown: "unknown", converts: "converts", works: "works" },
    } as const;
    const sorted = recommendForSave(options, compat);
    expect(sorted.map((o) => o.id)).toEqual(["program", "works", "converts", "unknown", "new"]);
    expect(sorted.map((o) => playStatus(o, compat.options[o.id as keyof typeof compat.options], compat.file).kind))
      .toEqual(["program", "ok", "ok", "unknown", "save"]);
  });
});

describe("playStatus", () => {
  it("is a tick when it installs, starts the game and syncs saves", () => {
    expect(playStatus(way()).kind).toBe("ok");
    expect(playStatus(way(), "works").kind).toBe("ok");
    // A save that converts still works; the note says so.
    const converts = playStatus(way(), "converts", "game.srm");
    expect(converts.kind).toBe("ok");
    expect(converts.lines[1]).toBe("Your current save can be converted (game.srm)");
  });

  it("shows the worst problem, and lists the others", () => {
    const s = playStatus(way({ install: false, launch: "program" }, { saves: { state: "not_synced", reason: "folders." } }), "new");
    expect(s.kind).toBe("install");
    expect(s.lines).toEqual([
      "Can't be installed here",
      "Play opens the program; pick your game there",
      "Starts without your current save",
      "Saves from Emu are not synced with RomM: folders.",
    ]);
    expect(playStatus(way({ launch: "no" })).kind).toBe("launch");
    expect(playStatus(way(), "unknown").kind).toBe("unknown");
    expect(playStatus(way({}, { saves: { state: "not_synced", reason: "r" } })).kind).toBe("local");
  });

  it("trusts this device's save check over the source's", () => {
    expect(playStatus(way({ saves: false })).kind).toBe("ok");
    expect(playStatus(way({ saves: false }, { saves: { state: "no_saves" } })).kind).toBe("ok");
    expect(playStatus(way({ saves: false }, { saves: undefined })).kind).toBe("local");
  });
});

describe("firstOptions", () => {
  const six = ["a", "b", "c", "d", "e", "f"].map((id) => way({}, { id }));
  const ids = (o: PlayOption[]) => o.map((x) => x.id);

  it("shows at most four, the rest under Show more", () => {
    expect(ids(firstOptions(six, false, null))).toEqual(["a", "b", "c", "d"]);
    expect(ids(firstOptions(six, false, "b"))).toEqual(["a", "b", "c", "d"]);
    expect(ids(firstOptions(six, true, null))).toHaveLength(6);
  });

  it("keeps the one picked in the fourth place when it ranks lower", () => {
    expect(ids(firstOptions(six, false, "f"))).toEqual(["a", "b", "c", "f"]);
  });
});
