import { beforeEach, describe, expect, it } from "vitest";
import { copies } from "./copies";

describe("the keys Android sends for a controller's buttons", () => {
  beforeEach(() => copies.clear());

  it("a held B's Back, sent when it is let go, doesn't go back a second time", () => {
    copies.padDown("back", "xbox");
    expect(copies.ofPad("back", 5_000, 300)).toBe(true); // Back came before Romora saw it let go
    copies.padUp("back", "xbox", 5_000);
    expect(copies.ofPad("back", 5_020, 300)).toBe(true);
    expect(copies.ofPad("back", 5_400, 300)).toBe(false); // the back gesture, later
  });

  it("on Nintendo's layout the copy of the lower button is Enter, whatever it means there", () => {
    copies.padDown("back", "switch");
    expect(copies.ofPad("confirm", 100, 150)).toBe(true);
    expect(copies.ofPad("back", 100, 150)).toBe(false);
    copies.padUp("back", "switch", 100);
    copies.padDown("confirm", "switch");
    expect(copies.ofPad("back", 1_000, 300)).toBe(true);
  });

  it("a key that comes first stands for the button after it", () => {
    copies.key("confirm", 100);
    expect(copies.ofKey("confirm", "xbox", 120)).toBe(true);
    expect(copies.ofKey("back", "switch", 120)).toBe(true);
    expect(copies.ofKey("confirm", "switch", 120)).toBe(false);
    expect(copies.ofKey("confirm", "xbox", 200)).toBe(false);
  });
});
