import { describe, expect, it } from "vitest";
import cases from "../../../src-tauri/src/title_cases.json";
import { sameTitle, titleKey } from "./titles";

describe("same title (shared cases with the core)", () => {
  it.each(cases.same)("%s = %s", (a, b) => expect(titleKey(b)).toBe(titleKey(a)));
  it.each(cases.different)("%s != %s", (a, b) => expect(sameTitle(a, b)).toBe(false));
});
