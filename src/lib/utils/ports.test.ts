import { describe, expect, it } from "vitest";
import type { GameRef } from "$lib/api/api";
import { portGames, portsOf, sameGame } from "./ports";

const port = (id: string, ...games: GameRef[]) => ({ id, kind: "port", games });
// As RecompLauncher lists them: the N64 original, Ocarina of Time 3D and a Switch 2 port.
const oot = { platform: "n64", title: "The Legend of Zelda: Ocarina of Time", igdb: 1029 };
const oot3d = { platform: "3ds", title: "The Legend of Zelda: Ocarina of Time 3D", igdb: 1039 };
const ootSwitch2 = { platform: "switch2", title: "The Legend of Zelda: Ocarina of Time", igdb: 405460 };

describe("same game", () => {
  it("is the same console and the same IGDB game or title, never a longer title", () => {
    expect(sameGame(oot, { platform: "n64", title: "The Legend of Zelda - Ocarina of Time" })).toBe(true);
    expect(sameGame(oot, { platform: "n64", title: "Zelda no Densetsu: Toki no Ocarina", igdb: 1029 })).toBe(true);
    expect(sameGame(oot, oot3d)).toBe(false);
    expect(sameGame(oot, ootSwitch2)).toBe(false);
    expect(sameGame(oot, { platform: "n64", title: "The Legend of Zelda: Ocarina of Time - Master Quest" })).toBe(false);
  });

  it("lists every port of exactly one game", () => {
    const items = [port("soh", oot), port("retuned", oot3d), port("hey", ootSwitch2), port("combo", oot, { platform: "n64", title: "Majora's Mask" })];
    expect(portsOf(items, oot).map((p) => p.id)).toEqual(["soh", "combo"]);
    expect(portsOf(items, oot3d).map((p) => p.id)).toEqual(["retuned"]);
  });

  it("matches the player's games by IGDB id too", () => {
    const mine = [{ platform: "n64", name: "Toki no Ocarina", igdb: 1029 }, { platform: "3ds", name: "Ocarina of Time 3D" }];
    expect(portGames(port("soh", oot), mine)).toEqual([mine[0]]);
  });
});
