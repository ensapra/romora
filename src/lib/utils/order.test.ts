import { describe, expect, it } from "vitest";
import type { Game } from "$lib/api/api";
import { byRecentPlay } from "./order";

const game = (id: string, last_played: number | null): Game => ({
  id,
  name: id,
  platform: "snes",
  platform_name: "Super Nintendo",
  size: 0,
  cover: null,
  has_cover: false,
  downloaded: true,
  deletable: false,
  last_played,
});

describe("byRecentPlay", () => {
  it("puts the most recently played first and keeps the rest in order", () => {
    const list = [game("a", null), game("b", 100), game("c", null), game("d", 300), game("e", 200)];
    expect(byRecentPlay(list).map((g) => g.id)).toEqual(["d", "e", "b", "a", "c"]);
  });

  it("does not change the list it is given", () => {
    const list = [game("a", null), game("b", 100)];
    byRecentPlay(list);
    expect(list.map((g) => g.id)).toEqual(["a", "b"]);
  });
});
