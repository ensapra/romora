import { describe, expect, it } from "vitest";
import type { Game, StoreItem } from "$lib/api/api";
import { initials, matchScore, nearlyEqual, normalize, search } from "./search";

const game = (id: string, name: string, platform: string, platform_name: string, downloaded = false): Game => ({
  id,
  name,
  platform,
  platform_name,
  size: 0,
  cover: null,
  has_cover: false,
  downloaded,
  deletable: downloaded,
  last_played: null,
});

const games: Game[] = [
  game("romm:1", "The Legend of Zelda: Ocarina of Time", "n64", "Nintendo 64", true),
  game("romm:2", "The Legend of Zelda: Majora's Mask", "n64", "Nintendo 64"),
  game("romm:3", "Super Mario 64", "n64", "Nintendo 64"),
  game("romm:4", "Pokémon Emerald", "gba", "Game Boy Advance", true),
  game("romm:5", "Crash Bandicoot", "psx", "PlayStation"),
  game("romm:6", "Sonic the Hedgehog", "genesis", "Genesis / Mega Drive"),
];

const items: StoreItem[] = [
  { id: "shipwright", name: "Ship of Harkinian", kind: "port", aliases: ["SoH"], description: null, homepage: null, systems: [], games: [{ platform: "n64", title: "The Legend of Zelda: Ocarina of Time" }] },
  { id: "zelda64recomp", name: "Zelda 64: Recompiled", kind: "port", description: null, homepage: null, systems: [], games: [{ platform: "n64", title: "The Legend of Zelda: Majora's Mask" }] },
  { id: "duckstation", name: "DuckStation", kind: "emulator", description: null, homepage: null, systems: ["psx"], games: [] },
  { id: "mgba", name: "mGBA", kind: "emulator", description: null, homepage: null, systems: ["gba", "gb", "gbc"], games: [] },
  { id: "azahar", name: "Azahar", kind: "emulator", aliases: ["Citra"], description: null, homepage: null, systems: ["3ds"], games: [] },
  { id: "ares", name: "ares", kind: "emulator", description: null, homepage: null, systems: ["n64", "genesis"], games: [] },
];

const find = (q: string) => search(q, games, items, new Set(["duckstation"]));
const ids = (rs: { id: string }[]) => rs.map((r) => r.id);

describe("normalize", () => {
  it("drops case, accents, apostrophes and punctuation", () => {
    expect(normalize("  Pokémon: Majora's  Mask! ")).toBe("pokemon majoras mask");
  });
});

describe("initials", () => {
  it("keeps numbers whole", () => {
    expect(initials(["super", "mario", "64"])).toBe("sm64");
  });
});

describe("nearlyEqual", () => {
  it("allows one changed, added, removed or swapped letter", () => {
    expect(nearlyEqual("zelda", "zelda")).toBe(true);
    expect(nearlyEqual("zelda", "zelde")).toBe(true);
    expect(nearlyEqual("zelda", "zeld")).toBe(true);
    expect(nearlyEqual("zelda", "zeelda")).toBe(true);
    expect(nearlyEqual("zelda", "zedla")).toBe(true);
    expect(nearlyEqual("zelda", "zxlxa")).toBe(false);
    expect(nearlyEqual("zelda", "zel")).toBe(false);
  });
});

describe("matchScore", () => {
  it("ranks exact over prefix over word prefix over contains", () => {
    const exact = matchScore("mario", "mario");
    const prefix = matchScore("mario", "mario kart");
    const word = matchScore("mario", "super mario 64");
    const inside = matchScore("ari", "super mario 64");
    expect(exact).toBeGreaterThan(prefix);
    expect(prefix).toBeGreaterThan(word);
    expect(word).toBeGreaterThan(inside);
    expect(inside).toBeGreaterThan(0);
  });

  it("matches initials", () => {
    expect(matchScore("sm64", "Super Mario 64")).toBeGreaterThan(700);
    expect(matchScore("oot", "The Legend of Zelda: Ocarina of Time")).toBeGreaterThan(600);
  });

  it("matches words in any order and forgives one typo", () => {
    expect(matchScore("mask majora", "Majora's Mask")).toBeGreaterThan(500);
    expect(matchScore("zedla", "The Legend of Zelda")).toBeGreaterThan(500);
  });

  it("matches letters in order when they sit close together", () => {
    expect(matchScore("dckstn", "DuckStation")).toBeGreaterThan(0);
    expect(matchScore("dn", "DuckStation")).toBe(0); // too short to guess
    expect(matchScore("xyz", "DuckStation")).toBe(0);
  });

  it("ignores accents in either side", () => {
    expect(matchScore("pokemon", "Pokémon Emerald")).toBeGreaterThan(900);
    expect(matchScore("pokémon", "Pokemon Emerald")).toBeGreaterThan(900);
  });

  it("returns 0 for an empty query", () => {
    expect(matchScore("  ", "anything")).toBe(0);
  });
});

describe("search", () => {
  it("finds games, the recomps that port them and nothing unrelated", () => {
    const r = find("ocarina");
    expect(ids(r.games)).toEqual(["romm:1"]);
    expect(ids(r.recomps)).toEqual(["shipwright"]);
    expect(r.emulators).toEqual([]);
  });

  it("finds recomps and emulators by alias", () => {
    expect(ids(find("soh").recomps)).toEqual(["shipwright"]);
    expect(ids(find("citra").emulators)).toEqual(["azahar"]);
  });

  it("finds games and emulators by console name or alias", () => {
    const r = find("ps1");
    expect(ids(r.games)).toEqual(["romm:5"]);
    expect(ids(r.emulators)).toEqual(["duckstation"]);
    expect(ids(find("mega drive").games)).toEqual(["romm:6"]);
    expect(ids(find("mega drive").emulators)).toEqual(["ares"]);
  });

  it("ranks name matches above console matches", () => {
    const r = find("zelda");
    expect(ids(r.games).slice(0, 2).sort()).toEqual(["romm:1", "romm:2"]);
    expect(ids(r.recomps)[0]).toBe("zelda64recomp");
  });

  it("puts downloaded games first when scores tie", () => {
    // Every Nintendo 64 game matches the console's slug equally well.
    const r = find("n64");
    expect(ids(r.games)[0]).toBe("romm:1");
    expect(ids(r.games)).toHaveLength(3);
  });

  it("combines words across name and console", () => {
    expect(ids(find("mario n64").games)).toEqual(["romm:3"]);
  });

  it("marks installed apps and downloaded games as ready", () => {
    expect(find("duckstation").emulators[0].ready).toBe(true);
    expect(find("mgba").emulators[0].ready).toBe(false);
    expect(find("emerald").games[0].ready).toBe(true);
  });

  it("returns nothing for a blank query", () => {
    expect(find("   ")).toEqual({ games: [], recomps: [], emulators: [] });
  });
});
