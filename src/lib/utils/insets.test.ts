import { describe, expect, it } from "vitest";
import { applyInsets } from "./insets";

const root = () => {
  const props = new Map<string, string>();
  return {
    props,
    style: { setProperty: (k: string, v: string) => props.set(k, v), removeProperty: (k: string) => props.delete(k) },
  } as unknown as HTMLElement & { props: Map<string, string> };
};

describe("applyInsets", () => {
  it("sets a variable per covered side and clears the rest", () => {
    const el = root();
    el.style.setProperty("--inset-left", "10px");
    applyInsets({ top: 24.36, bottom: 48, right: 0 }, el);
    expect(Object.fromEntries((el as unknown as { props: Map<string, string> }).props)).toEqual({ "--inset-top": "24.4px", "--inset-bottom": "48px" });
  });
  it("ignores missing or bad values", () => {
    const el = root();
    applyInsets(undefined, el);
    applyInsets({ top: Number.NaN }, el);
    expect((el as unknown as { props: Map<string, string> }).props.size).toBe(0);
  });
});
