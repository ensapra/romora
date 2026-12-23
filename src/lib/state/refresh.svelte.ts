// Refresh, wherever it is pressed (the header, a controller, the keyboard, "Try again"): asks RomM
// again first, then reloads the library, and picks up what had failed because RomM was gone.
import { checkRomm, romm } from "./rommStatus.svelte";
import { openSettings } from "./settingsWindow.svelte";
import { resumeDownload } from "./downloads.svelte";
import { syncSave } from "./gameSaves.svelte";
import { lib, loadApps, loadGames } from "./state.svelte";

export const refresh = $state({ running: false });

let current: Promise<void> | null = null;

/** Reconnects to RomM and reloads everything on screen. Pressing it twice runs it once. `quiet`:
 * the screen asking already shows how the connection is, so a failure needs no notice. */
export function refreshAll(opts: { quiet?: boolean } = {}): Promise<void> {
  current ??= run(!!opts.quiet).finally(() => {
    current = null;
    refresh.running = false;
  });
  return current;
}

async function run(quiet: boolean) {
  refresh.running = true;
  const wasDown = romm.state === "error";
  await checkRomm({ fresh: true });
  const down = romm.state === "error";
  // With RomM gone, asking it for the list would only fail: the games already known stay on screen.
  await Promise.all([loadGames(!down), loadApps()]);
  if (down) return quiet ? undefined : sayWhy();
  if (lib.noticeAction && lib.noticeAction.for === lib.notice && lib.notice.startsWith(DOWN)) lib.notice = "";
  if (wasDown && romm.state === "ok") void recover();
}

const DOWN = "Could not connect to RomM";

/** Why RomM can't be reached, and the way to Settings › RomM to put it right. */
function sayWhy() {
  const why = romm.message.replace(/\.$/, "");
  lib.notice = `${DOWN}: ${why}.`;
  lib.noticeAction = { for: lib.notice, label: /sign[- ]?in/i.test(why) ? "Sign in again" : "RomM settings", run: () => openSettings("romm") };
}

/** RomM is back: tries again what failed without it. Saves two devices changed still ask. */
async function recover() {
  for (const j of lib.jobs) if (j.status === "failed" && (j.kind === "game" || j.kind === "save")) void resumeDownload(j.id);
  for (const id of Object.keys(lib.saveIssues)) if (!lib.saveConflicts.some((c) => c.game_id === id)) await syncSave(id);
}
