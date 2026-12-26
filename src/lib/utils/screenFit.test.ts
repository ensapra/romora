import { describe, expect, it } from "vitest";
import { viewportFor } from "./screenFit";

const normal = "width=device-width, initial-scale=1, viewport-fit=cover";

describe("viewportFor", () => {
  it("leaves the page alone when it is drawn at its screen's density", () => {
    expect(viewportFor({ width: 1080, density: 2.625 }, 2.625)).toBe(normal);
    expect(viewportFor({ width: 1080, density: 2.625 }, 2.6250001)).toBe(normal);
  });
  it("makes up for the density of the screen the page started on", () => {
    expect(viewportFor({ width: 1240, density: 2.5 }, 2)).toBe("width=496, initial-scale=1.2500, minimum-scale=1.2500, maximum-scale=1.2500, viewport-fit=cover");
    expect(viewportFor({ width: 1240, density: 2 }, 2.5)).toMatch(/^width=620, initial-scale=0\.8000/);
  });
  it("ignores missing numbers", () => {
    expect(viewportFor(undefined, 2)).toBe(normal);
    expect(viewportFor({ width: 0, density: 2 }, 3)).toBe(normal);
  });
});
