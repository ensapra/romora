import { describe, expect, it } from "vitest";
import type { Game, Installed, StoreItem } from "$lib/api/api";
import { byLastPlayed, byLetter, byState, consoleFolders, letterOf, readyFirst } from "./libraryGroups";

const game = (name: string, platform = "snes", last_played: number | null = null): Game => ({
  id: name,
  name,
  platform,
  platform_name: platform.toUpperCase(),
  size: 0,
  cover: null,
  has_cover: false,
  downloaded: false,
  deletable: false,
  last_played,
});
const app = (id: string): Installed => ({ id, version: "1", file: "", path: "" });
const item = (id: string, kind: "port" | "emulator", systems: string[], games: { platform: string; title: string }[] = []): StoreItem =>
  ({ id, name: id, kind, description: null, homepage: null, systems, games }) as StoreItem;

describe("letterOf", () => {
  it("files names by their first letter, folding accents, with digits and symbols under #", () => {
    expect(letterOf("Super Metroid")).toBe("S");
    expect(letterOf("Ōkami")).toBe("O");
    expect(letterOf("'Splosion Man")).toBe("S");
    expect(letterOf("1942")).toBe("#");
  });
});

describe("byLetter", () => {
  it("makes one section per letter, in order, names sorted inside", () => {
    const s = byLetter([game("Zelda"), game("1942"), game("Advance Wars"), game("aero")]);
    expect(s.map((x) => x.title)).toEqual(["#", "A", "Z"]);
    expect(s[1].list.map((g) => g.name)).toEqual(["Advance Wars", "aero"]);
  });
});

describe("byState", () => {
  it("puts ready first, then needs a way to play, then not downloaded, skipping empty ones", () => {
    const state = (g: Game) => (g.name === "a" ? "missing" : g.name === "b" ? "ready" : "missing");
    expect(byState([game("a"), game("b")], state).map((s) => s.title)).toEqual(["Ready to play", "Not downloaded"]);
    expect(readyFirst([game("a"), game("b")], state).map((g) => g.name)).toEqual(["b", "a"]);
  });
});

describe("byLastPlayed", () => {
  it("buckets by how long ago, never played last", () => {
    const now = 100 * 86_400;
    const s = byLastPlayed([game("old", "snes", 0), game("new", "snes", now - 3600), game("none"), game("mid", "snes", now - 10 * 86_400)], now);
    expect(s.map((x) => [x.title, x.list.map((g) => g.name)])).toEqual([
      ["This week", ["new"]],
      ["This month", ["mid"]],
      ["Earlier", ["old"]],
      ["Never played", ["none"]],
    ]);
  });
});

describe("consoleFolders", () => {
  const items = [
    item("sm64", "port", [], [{ platform: "n64", title: "Super Mario 64" }]),
    item("zelda", "port", [], [{ platform: "n64", title: "Ocarina of Time" }]),
    item("ares", "emulator", ["n64", "snes", "psx"]),
    item("ds", "emulator", ["psx"]),
  ];
  it("gives each console its games, installed ports and the installed emulators that play it", () => {
    const { folders, others } = consoleFolders([game("Super Metroid", "snes")], [app("sm64"), app("ares"), app("mystery")], items);
    expect(folders.map((f) => f.id)).toEqual(["snes", "n64"]);
    const n64 = folders.find((f) => f.id === "n64")!;
    expect(n64.ports.map((p) => p.title)).toEqual(["Super Mario 64"]);
    expect(n64.emulators.map((e) => e.item.id)).toEqual(["ares"]);
    expect(n64.morePorts).toBe(1);
    // ares plays PlayStation too, but there are no PlayStation games: no empty folder for it.
    expect(folders.some((f) => f.id === "psx")).toBe(false);
    expect(others.map((a) => a.id)).toEqual(["mystery"]);
  });
  it("names the Store's emulators for a console that has none installed", () => {
    const { folders } = consoleFolders([game("Final Fantasy VII", "psx")], [app("ares")], items);
    const psx = folders.find((f) => f.id === "psx")!;
    expect(psx.emulators.map((e) => e.item.id)).toEqual(["ares"]);
    expect(psx.moreEmulators.map((i) => i.id)).toEqual(["ds"]);
  });
  it("lists an emulator that fits no folder with the others", () => {
    expect(consoleFolders([], [app("ds")], items).others.map((a) => a.id)).toEqual(["ds"]);
  });
});
