import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ rommAccount: vi.fn(), rommCheck: vi.fn() }));
vi.mock("$lib/api/api", () => ({ api: mocks }));

const { checkRomm, reportRomm, romm } = await import("./rommStatus.svelte");

/** One RomM check the test answers when it wants to. */
function pending() {
  let answer!: (r: { ok: boolean; message: string }) => void;
  mocks.rommCheck.mockImplementationOnce(() => new Promise((r) => (answer = r)));
  return (ok: boolean, message: string) => answer({ ok, message });
}
const tick = () => new Promise((r) => setTimeout(r));

describe("checkRomm", () => {
  beforeEach(() => {
    mocks.rommCheck.mockReset();
    mocks.rommAccount.mockReset().mockResolvedValue({ url: "https://romm.local", username: "pau" });
    Object.assign(romm, { state: "off", message: "", checkedAt: 0 });
  });

  it("joins a check already running", async () => {
    const answer = pending();
    const first = checkRomm();
    const second = checkRomm();
    await tick();
    answer(true, "Connected");
    await Promise.all([first, second]);
    expect(mocks.rommCheck).toHaveBeenCalledTimes(1);
    expect(romm.state).toBe("ok");
  });

  it("a fresh check asks again and the older answer is dropped, whichever comes last", async () => {
    const old = pending();
    const background = checkRomm();
    await tick();
    const now = pending();
    const fresh = checkRomm({ fresh: true });
    await tick();
    expect(mocks.rommCheck).toHaveBeenCalledTimes(2);
    now(true, "Connected");
    await fresh;
    expect(romm).toMatchObject({ state: "ok", message: "Connected" });
    old(false, "Could not reach RomM");
    await background;
    expect(romm).toMatchObject({ state: "ok", message: "Connected" });
  });

  it("a sign-in's answer outlives a check that was already running", async () => {
    const old = pending();
    const background = checkRomm();
    await tick();
    reportRomm(true, "Signed in");
    old(false, "Your RomM sign-in expired");
    await background;
    expect(romm).toMatchObject({ state: "ok", message: "Signed in" });
  });
});
