import { describe, expect, it } from "vitest";
import { entryItem, nextItem, nextRegion, type Item, type Rect } from "./spatial";

const box = (left: number, top: number, w: number, h: number): Rect => ({ left, top, right: left + w, bottom: top + h });
const item = (ref: string, r: Rect, region: unknown = "page", scroller?: unknown): Item<string> => ({ ref, rect: r, region, scrollers: scroller ? [scroller] : [] });
/** `cols` cards of 100×150, 14 apart, in rows from `top`. */
const grid = (name: string, cols: number, count: number, top = 0) =>
  Array.from({ length: count }, (_, i) => item(`${name}${i}`, box((i % cols) * 114, top + Math.floor(i / cols) * 164, 100, 150)));
const from = (items: Item<string>[], ref: string) => items.find((i) => i.ref === ref)!;
const go = (items: Item<string>[], ref: string, dir: "up" | "down" | "left" | "right", column?: Rect) => nextItem(from(items, ref), items, dir, column)?.ref ?? null;

describe("in a grid", () => {
  const items = grid("g", 4, 10);
  it("moves one card at a time and stays in the row", () => {
    expect(go(items, "g0", "right")).toBe("g1");
    expect(go(items, "g5", "left")).toBe("g4");
    expect(go(items, "g3", "right")).toBeNull();
    expect(go(items, "g4", "left")).toBeNull();
  });
  it("keeps the column, and stops at the top and bottom", () => {
    expect(go(items, "g1", "down")).toBe("g5");
    expect(go(items, "g6", "up")).toBe("g2");
    expect(go(items, "g1", "up")).toBeNull();
    expect(go(items, "g8", "down")).toBeNull();
  });
  it("steps to the end of a shorter last row, and back to the column it came from", () => {
    expect(go(items, "g7", "down")).toBe("g9");
    expect(go(items, "g9", "up", from(items, "g7").rect)).toBe("g7");
  });
  it("still finds the neighbour of a card drawn larger while focused", () => {
    const grown = items.map((i) => (i.ref === "g1" ? { ...i, rect: box(104, -15, 120, 180) } : i));
    expect(go(grown, "g1", "right")).toBe("g2");
    expect(go(grown, "g1", "down")).toBe("g5");
  });
});

describe("between unlike rows", () => {
  const banner = item("banner", box(0, 0, 900, 200));
  const more = item("more", box(800, 220, 100, 30));
  const items = [banner, more, ...grid("g", 7, 7, 260)];
  it("goes down past a heading's far button to the list under it, and reaches the button going up", () => {
    const rows = [...grid("a", 7, 7), item("more", box(800, 170, 60, 30)), ...grid("g", 7, 3, 220)];
    expect(go(rows, "a0", "down")).toBe("g0");
    expect(go(rows, "a6", "down")).toBe("more");
    expect(go(rows, "g0", "up")).toBe("more");
  });
  it("never skips a row it can't come back to", () => {
    expect(go(items, "banner", "down")).toBe("more");
    expect(go([item("a", box(0, 0, 100, 40)), item("save", box(800, 80, 60, 30))], "a", "down")).toBe("save");
    expect(go(items, "more", "up")).toBe("banner");
  });
  it("starts a row at its first item when coming from a full-width one", () => {
    const plain = items.filter((i) => i.ref !== "more");
    expect(go(plain, "banner", "down")).toBe("g0");
    expect(go(plain, "banner", "down", from(items, "g3").rect)).toBe("g3");
  });
  it("prefers what lines up over what is merely close", () => {
    const row = [item("label", box(0, 0, 300, 40)), item("low", box(320, 30, 50, 30)), item("level", box(400, 5, 50, 30))];
    expect(go(row, "label", "right")).toBe("low");
    expect(go(row, "level", "left")).toBe("low");
  });
});

describe("a list that scrolls on its own", () => {
  // The dialog's button sits over list items that are scrolled out of sight above.
  const items = [item("play", box(0, 90, 100, 40), "page"), ...[0, 1, 2, 3].map((i) => item(`row${i}`, box(0, 60 + i * 50, 300, 40), "page", "list"))];
  it("is walked to its end before leaving it", () => {
    expect(go(items, "row2", "up")).toBe("row1");
    expect(go(items, "row1", "up")).toBe("row0");
  });
  it("does not hide a list inside it, or skip one on the way", () => {
    const nested = [item("top", box(0, 0, 100, 40)), item("inner", box(0, 60, 100, 40), "page", "list"), item("bottom", box(0, 120, 100, 40))];
    expect(go(nested, "top", "down")).toBe("inner");
  });
  it("is walked to its end before its pinned header", () => {
    const head = { ...item("back", box(0, 0, 100, 40)), pinned: "header" };
    const under = [head, item("one", box(0, -60, 300, 40)), item("two", box(0, 20, 300, 40)), item("three", box(0, 80, 300, 40))];
    expect(go(under, "three", "up")).toBe("two");
    expect(go(under, "one", "down")).toBe("two");
    expect(go([head, under[3]], "three", "up")).toBe("back");
  });
  it("can be left", () => {
    const below = [...items, item("save", box(0, 400, 100, 40))];
    expect(go(below, "row3", "down")).toBe("save");
  });
});

describe("parts of the screen", () => {
  const rail = { id: "rail", rect: box(0, 0, 200, 800) };
  const pane = { id: "pane", rect: box(240, 0, 600, 800) };
  const bar = { id: "bar", rect: box(0, -60, 840, 50) };
  const items = [item("a", box(0, 0, 200, 100), "rail"), item("b", box(0, 500, 200, 100), "rail"), item("p", box(260, 300, 100, 40), "pane"), item("q", box(700, 300, 100, 40), "pane")];
  it("stay together: only the end of one leads to the next", () => {
    expect(go(items, "q", "left")).toBe("p");
    expect(go(items, "p", "left")).toBeNull();
    expect(nextRegion(from(items, "p").rect, [rail, bar], "left")?.id).toBe("rail");
    expect(nextRegion(from(items, "a").rect, [pane, bar], "right")?.id).toBe("pane");
    expect(nextRegion(from(items, "a").rect, [pane, bar], "up")?.id).toBe("bar");
    expect(nextRegion(from(items, "b").rect, [pane, bar], "down")).toBeNull();
  });
  it("are entered at the nearest item, even when nothing is level with it", () => {
    expect(entryItem(from(items, "p").rect, items.filter((i) => i.region === "rail"), "left")?.ref).toBe("b");
    expect(entryItem(from(items, "p").rect, [], "left")).toBeNull();
  });
});
