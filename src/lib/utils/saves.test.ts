import { describe, expect, it } from "vitest";
import { savedWhen, saveWarning, saveWarningDetail } from "./saves";

describe("saveWarning", () => {
  it("warns only when saves stay on the device", () => {
    expect(saveWarning({ name: "PPSSPP", saves: { state: "not_synced", reason: "folders." } })).toBe(
      "Saves stay on this device, not synced with RomM",
    );
    expect(saveWarningDetail({ name: "PPSSPP", saves: { state: "not_synced", reason: "folders." } })).toBe(
      "Saves from PPSSPP are not synced with RomM: folders.",
    );
    expect(saveWarning({ name: "mGBA", saves: { state: "synced" } })).toBeNull();
    expect(saveWarning({ name: "Stella", saves: { state: "no_saves" } })).toBeNull();
    expect(saveWarning({ name: "Port", saves: { state: "from_profile" } })).toBeNull();
    expect(saveWarning({ name: "Old", saves: undefined })).toBeNull();
  });
});

describe("savedWhen", () => {
  it("formats disk timestamps like server timestamps", () => {
    const seconds = Math.floor(Date.now() / 1000) - 120;
    expect(savedWhen(String(seconds))).toBe(savedWhen(seconds));
    expect(savedWhen(new Date(seconds * 1000).toISOString())).toBe(savedWhen(seconds));
  });
});
