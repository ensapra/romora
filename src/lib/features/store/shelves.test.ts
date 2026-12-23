import { describe, expect, it } from "vitest";
import type { StoreItem } from "$lib/api/api";
import { byConsole, forYou, newest, popular, usefulEmulators } from "./shelves";
import { gameKey, type Mine } from "$lib/utils/storeRank";

const port = (id: string, more: Partial<StoreItem> = {}) => ({ id, name: id, kind: "recomp", description: null, homepage: null, systems: [], games: [{ platform: "n64", title: id }], ...more }) as StoreItem;
const emulator = (id: string, systems: string[], more: Partial<StoreItem> = {}) => port(id, { kind: "emulator", games: [], systems, ...more });
const mine: Mine = { games: new Set([gameKey("n64", "Kart")]), igdb: new Set(), perConsole: new Map([["snes", 1], ["n64", 4]]) };
const ids = (row: { item: StoreItem }[]) => row.map((x) => x.item.id);
const none = () => false;

describe("the Store's rows", () => {
  it("offers ports of the player's games, and without any the most relevant ones", () => {
    const items = [port("Other"), port("Kart"), emulator("Emu", ["n64"])];
    expect(forYou(items, mine, none)).toEqual([{ item: items[1], console: "n64" }]);
    expect(ids(forYou([items[0], items[2]], mine, none))).toEqual(["Other"]);
    expect(ids(forYou(items, mine, (i) => i.id === "Kart"))).toEqual(["Other"]);
  });
  it("covers the player's consoles first, once each", () => {
    const items = [emulator("Any", ["gb"]), emulator("Both", ["n64", "snes"]), emulator("Super", ["snes"]), emulator("No", ["n64"], { support: { install: false } as StoreItem["support"] })];
    expect(usefulEmulators(items, mine).map((x) => [x.item.id, x.console])).toEqual([["Both", "n64"], ["Super", "snes"], ["Any", undefined]]);
  });
  it("sorts by popularity and by date, leaving out what has none", () => {
    expect(ids(popular([port("a"), port("b", { popularity: 9 })]))).toEqual(["b", "a"]);
    const dated = [port("old", { added: "2024-01-01" }), port("new", { added: "2026-01-01" }), port("undated"), port("tail", { added: "2026-02-02" }), port("x"), port("y")];
    expect(ids(newest(dated.map((item) => ({ item, score: 1 }))))).toEqual(["new", "old"]);
  });
  it("puts an emulator in every console it plays and counts what is installed", () => {
    const shelves = byConsole([emulator("Both", ["n64", "snes"]), port("Kart")], (i) => i.id === "Both");
    expect(shelves.map((s) => [s.id, s.ports.length, s.emulators.length, s.have]).sort()).toEqual([["n64", 1, 1, 1], ["snes", 0, 1, 1]]);
  });
});
