import { describe, expect, it } from "vitest";
import { detectFamily, heldActions, repeatDelay, stickDirection, stickScroll } from "./pads";

const pad = (pressed: number[] = [], values: Record<number, number> = {}) => ({
  axes: [0, 0, 0, 0],
  buttons: Array.from({ length: 17 }, (_, i) => ({ pressed: pressed.includes(i), value: values[i] ?? (pressed.includes(i) ? 1 : 0) })),
});

describe("which controller it is", () => {
  it("tells the makers apart by name or vendor id", () => {
    expect(detectFamily("Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)")).toBe("xbox");
    expect(detectFamily("Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)")).toBe("playstation");
    expect(detectFamily("Pro Controller (STANDARD GAMEPAD Vendor: 057e Product: 2009)")).toBe("switch");
    expect(detectFamily("8BitDo something")).toBe("xbox");
  });
});

describe("held buttons", () => {
  it("maps by position, and swaps A and B on Nintendo's pads only", () => {
    expect([...heldActions(pad([0, 3, 14]), "xbox", null)]).toEqual(["confirm", "options", "left"]);
    expect([...heldActions(pad([0]), "switch", null)]).toEqual(["back"]);
    expect([...heldActions(pad([1]), "switch", null)]).toEqual(["confirm"]);
    expect([...heldActions(pad([2]), "switch", null)]).toEqual(["secondary"]);
  });
  it("counts a half pulled trigger, and the stick as a direction", () => {
    expect([...heldActions(pad([], { 6: 0.7, 7: 0.2 }), "xbox", "down")]).toEqual(["pagePrev", "down"]);
  });
  it("copes with a controller that has fewer buttons", () => {
    expect([...heldActions({ axes: [], buttons: [{ pressed: true, value: 1 }] }, "xbox", null)]).toEqual(["confirm"]);
  });
});

describe("the left stick", () => {
  it("ignores a resting or drifting stick", () => {
    expect(stickDirection(0.2, -0.3, null)).toBeNull();
    expect(stickDirection(0.45, 0, null)).toBeNull();
  });
  it("keeps going until it is clearly let go", () => {
    expect(stickDirection(0.6, 0, null)).toBe("right");
    expect(stickDirection(0.45, 0, "right")).toBe("right");
    expect(stickDirection(0.3, 0, "right")).toBeNull();
  });
  it("does not flicker between two directions on a diagonal", () => {
    expect(stickDirection(0.6, 0.65, "right")).toBe("right");
    expect(stickDirection(0.65, 0.6, "down")).toBe("down");
    expect(stickDirection(0.4, 0.8, "right")).toBe("down");
    expect(stickDirection(-0.8, 0, "right")).toBe("left");
  });
});

it("scrolls gently near the centre and only past the dead zone", () => {
  expect(stickScroll(0.15, 16)).toBe(0);
  expect(stickScroll(-1, 16)).toBeCloseTo(-25.6);
  expect(stickScroll(0.4, 16)).toBeLessThan(5);
});

it("repeats after a pause, then faster, down to a limit", () => {
  const delays = Array.from({ length: 20 }, (_, i) => repeatDelay(i));
  expect(delays[0]).toBeGreaterThan(delays[1] * 2);
  for (let i = 1; i < delays.length; i++) expect(delays[i]).toBeLessThanOrEqual(delays[i - 1]);
  expect(delays.at(-1)).toBe(45);
});
