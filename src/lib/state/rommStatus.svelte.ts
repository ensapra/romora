// Whether the RomM connection works right now, for the dot in the header and in Settings › RomM.
// One cheap check (heartbeat plus one signed-in request) every few minutes, when the window
// comes back into view and when the network returns.
import { api } from "$lib/api/api";

export type RommState = "off" | "checking" | "ok" | "error";

export const romm = $state({
  state: "off" as RommState,
  /** What the last check said, e.g. "Connected to romm.local · RomM 4.4, signed in as pau". */
  message: "",
  /** When the last check finished (ms since epoch), 0 before the first one. */
  checkedAt: 0,
});

const EVERY = 3 * 60_000;
/** A focus or online event sooner than this after the last check doesn't check again. */
const FRESH = 30_000;

let running: Promise<void> | null = null;
/** Counts the checks: only the newest one's answer counts. */
let latest = 0;

/** Checks now and updates `romm`. Joins a check already running, unless `fresh`: a player pressing
 * Refresh wants to know how it is now, not what a check from before says. */
export function checkRomm(opts: { fresh?: boolean } = {}): Promise<void> {
  if (running && !opts.fresh) return running;
  const mine = ++latest;
  const check = (async () => {
    let answer: { state: RommState; message: string };
    try {
      if (!(await api.rommAccount())) answer = { state: "off", message: "RomM is not set up" };
      else {
        // Keep a known answer on screen while re-checking; only the first check shows "checking".
        if (romm.state === "off") romm.state = "checking";
        const r = await api.rommCheck();
        answer = { state: r.ok ? "ok" : "error", message: r.message };
      }
    } catch (e) {
      answer = { state: "error", message: String(e) };
    }
    if (mine !== latest) return running ?? undefined; // a newer check took over: wait for its answer
    running = null;
    Object.assign(romm, answer, { checkedAt: Date.now() });
  })();
  return (running = check);
}

/** Sets the answer from a check that ran elsewhere (Settings' "Connect and verify"). */
export function reportRomm(ok: boolean, message: string) {
  latest++; // whatever is still being asked is older than this
  running = null;
  Object.assign(romm, { state: ok ? "ok" : "error", message, checkedAt: Date.now() });
}

/** Starts watching the connection; returns the function that stops it. */
export function startRommWatch(): () => void {
  const soon = () => {
    if (document.visibilityState === "visible" && Date.now() - romm.checkedAt > FRESH) void checkRomm();
  };
  const offline = () => { if (romm.state !== "off") reportRomm(false, "This device is offline"); };
  void checkRomm();
  const timer = setInterval(() => { if (document.visibilityState === "visible") void checkRomm(); }, EVERY);
  document.addEventListener("visibilitychange", soon);
  window.addEventListener("online", soon);
  window.addEventListener("offline", offline);
  return () => {
    clearInterval(timer);
    document.removeEventListener("visibilitychange", soon);
    window.removeEventListener("online", soon);
    window.removeEventListener("offline", offline);
  };
}
