import { describe, expect, it } from "vitest";
import type { StoreItem } from "$lib/api/api";
import { featured, gameKey, rank, stackByGame, type Mine } from "./storeRank";

const port = (id: string, title: string, extra: Partial<StoreItem> = {}): StoreItem => ({
  id, name: id, kind: "port", description: null, homepage: null, systems: [], games: [{ platform: "n64", title }], ...extra,
});
const none: Mine = { games: new Set(), perConsole: new Map() };
const day = (n: number) => new Date(Date.now() - n * 86_400_000).toISOString().slice(0, 10);

describe("store ranking", () => {
  it("puts ports of the player's games first", () => {
    const mine: Mine = { games: new Set([gameKey("n64", "Banjo-Kazooie")]), perConsole: new Map([["n64", 1]]) };
    const r = rank([port("popular", "Other", { popularity: 9000 }), port("banjo", "Banjo-Kazooie")], mine);
    expect(r[0].item.id).toBe("banjo");
  });

  it("keeps new entries nobody plays, or without pictures, off the banner", () => {
    const art = { banner: "https://x/y.png" };
    const items = [
      port("fresh-good", "A", { ...art, added: day(2), popularity: 5000, rating: { score: 4.8, count: 40 } }),
      port("fresh-nobody", "B", { ...art, added: day(1) }),
      port("fresh-no-art", "C", { added: day(1), popularity: 6000 }),
      port("old-hit", "D", { ...art, added: day(400), popularity: 9000 }),
    ];
    const slides = featured(rank(items, none));
    expect(slides.map((s) => s.item.id)).toEqual(["fresh-good", "old-hit"]);
    expect(slides[0].tag).toBe("New");
  });

  it("stacks a console's ports by game", () => {
    const stacks = stackByGame([port("soh", "The Legend of Zelda: Ocarina of Time"), port("hey", "The Legend of Zelda - Ocarina of Time"), port("mk", "Mario Kart 64")], "n64");
    expect(stacks.map((s) => s.ports.map((p) => p.id))).toEqual([["soh", "hey"], ["mk"]]);
  });
});
