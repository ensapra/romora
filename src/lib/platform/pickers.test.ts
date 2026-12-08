import { describe, expect, it } from "vitest";
import { androidTreePath } from "./pickers";

const tree = (id: string) => `content://com.android.externalstorage.documents/tree/${encodeURIComponent(id)}`;

describe("androidTreePath", () => {
  it("maps internal storage and SD card folders to paths", () => {
    expect(androidTreePath(tree("primary:Games/Roms"))).toBe("/storage/emulated/0/Games/Roms");
    expect(androidTreePath(tree("primary:"))).toBe("/storage/emulated/0");
    expect(androidTreePath(tree("1A2B-3C4D:Saves"))).toBe("/storage/1A2B-3C4D/Saves");
  });

  it("refuses other providers and odd ids", () => {
    expect(androidTreePath("content://com.google.android.apps.docs.storage/tree/abc")).toBeNull();
    expect(androidTreePath(tree("primary:Games/../../data"))).toBeNull();
    expect(androidTreePath(tree("home:Games"))).toBeNull();
    expect(androidTreePath("/storage/emulated/0/Games")).toBeNull();
  });
});
