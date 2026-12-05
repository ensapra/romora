import { describe, expect, it, vi } from "vitest";
import type { Download } from "../api";
import { openExternalInstaller } from "./applications";

const release = (status: Download["scan"]["status"] = "clean"): Download => ({
  version: "1.2.0",
  file: "emulator.apk",
  url: "https://example.org/emulator.apk",
  size: 4096,
  digest: null,
  sha256: "reviewed-sha256",
  scan: { status, flagged: status === "flagged" ? 2 : 0, engines: 70, link: null },
});

describe("external app installation", () => {
  it("requires review before opening a flagged APK", async () => {
    const open = vi.fn(async () => {});
    const result = await openExternalInstaller("emulator", null, async () => release("flagged"), open);
    expect(result).toMatchObject({ status: "review", download: { sha256: "reviewed-sha256" } });
    expect(open).not.toHaveBeenCalled();
  });

  it("refreshes the review when the release hash changes", async () => {
    const open = vi.fn(async () => {});
    const result = await openExternalInstaller("emulator", "old-sha256", async () => release("clean"), open);
    expect(result).toMatchObject({ status: "changed", download: { sha256: "reviewed-sha256" } });
    expect(open).not.toHaveBeenCalled();
  });

  it("opens the exact flagged APK after its hash is accepted", async () => {
    const open = vi.fn(async () => {});
    const result = await openExternalInstaller("emulator", "reviewed-sha256", async () => release("flagged"), open);
    expect(result.status).toBe("opened");
    expect(open).toHaveBeenCalledWith("https://example.org/emulator.apk");
  });

  it("opens a clean APK without a confirmation", async () => {
    const open = vi.fn(async () => {});
    const result = await openExternalInstaller("emulator", null, async () => release(), open);
    expect(result.status).toBe("opened");
    expect(open).toHaveBeenCalledTimes(1);
  });
});
