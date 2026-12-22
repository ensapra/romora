import { describe, expect, it } from "vitest";
import { saveKind, saveName, savedWhen, saveWarning, saveWarningDetail } from "./saves";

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

describe("saveName", () => {
  const when = new Date(2026, 11, 21, 19, 18, 40);
  it("is the port or emulator, the date, and the hour and minutes, in local time", () => {
    expect(saveName("Dusklight", when.toISOString())).toBe("dusklight_20261221_1918");
    expect(saveName("Dusklight", String(when.getTime() / 1000))).toBe("dusklight_20261221_1918");
    expect(saveName("Mario Kart 64: Recompiled", new Date(2026, 0, 2, 3, 4).toISOString())).toBe("mario-kart-64-recompiled_20260102_0304");
  });
  it("says only save when nobody knows whose it is", () => {
    expect(saveName(null, when.toISOString())).toBe("save_20261221_1918");
    expect(saveName("mGBA", "")).toBe("mgba");
  });
  it("names the kind of file", () => {
    expect(saveKind("01-GZ2E-gczelda2 [2026-12-15_22-16-30-182].gci")).toBe("GCI");
    expect(saveKind("save")).toBe("");
  });
});
