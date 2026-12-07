import { describe, expect, it } from "vitest";
import { moveItem, sourceFieldsValid } from "./sources";

describe("source helpers", () => {
  it("validates only required registry fields", () => {
    const fields = [
      { id: "url", label: "Address", kind: "text" as const, required: true },
      { id: "name", label: "Name", kind: "text" as const, required: false },
    ];
    expect(sourceFieldsValid(fields, { url: "  https://romm.test ", name: "" })).toBe(true);
    expect(sourceFieldsValid(fields, { url: "  ", name: "server" })).toBe(false);
    expect(sourceFieldsValid([{ id: "password", label: "Password", kind: "password", required: true }], { password: "  " })).toBe(true);
  });

  it("moves items one step and leaves boundary moves unchanged", () => {
    expect(moveItem(["local", "romm", "libretro"], 1, -1)).toEqual(["romm", "local", "libretro"]);
    const original = ["one", "two"];
    expect(moveItem(original, 0, -1)).toBe(original);
  });
});
