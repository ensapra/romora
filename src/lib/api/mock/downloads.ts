// The download queue and what happens to finished files.
import type { DownloadJob, Game } from "../api";
import { createQueue } from "./queue";
import { emit, now, NOT_MINE } from "./core";
import { games } from "./sampleGames";
import { installedApps } from "./sampleStore";
import { choices } from "./play";
import { stuckSaves, versionsFor } from "./apps";

let downloadSettings = { max_downloads: 2, max_speed_mbps: 0, auto_update_apps: true };
/** The version asked for of an app being installed, when not the newest. */
export const askedVersion = new Map<string, string>();
export const queue = createQueue(emit, (id) => {
  const g = games.find((x) => x.id === id);
  if (g) g.downloaded = true;
  else if (id.startsWith("save:")) return;
  else {
    const app = id.slice(4);
    const version = askedVersion.get(app) ?? "v1.2.2";
    askedVersion.delete(app);
    for (const v of versionsFor(app)) {
      if (v.version === version) v.installed = true;
      v.current = v.version === version;
    }
    installedApps.set(app, { id: app, version, file: "", path: "" });
  }
});
// As if Romora was closed half way through a download, plus one that finished earlier.
queue.seed({
  id: games[3].id, title: games[3].name, subtitle: games[3].platform_name, kind: "game", status: "paused",
  steps: ["download", "install"], step: "download", received: Math.round(games[3].size * 0.41), total: games[3].size,
  speed: 0, eta: null, error: null, added: now - 3_000, finished: null,
});
queue.seed({
  id: "app:duckstation", title: "DuckStation", subtitle: "v0.1-9226", kind: "emulator", status: "done",
  steps: ["download", "verify", "extract", "install"], step: "install", received: 61_000_000, total: 61_000_000,
  speed: 0, eta: null, error: null, added: now - 7_400, finished: now - 7_200,
});
// Saves go through Downloads too: one sent, one brought here, one that failed to send.
const saveJob = (g: Game, file: string, step: "upload" | "download", size: number, ago: number, error: string | null = null): DownloadJob => ({
  id: `save:${g.id}/${file}`, title: g.name, subtitle: file, kind: "save", status: error ? "failed" : "done",
  steps: [step], step, received: error ? 0 : size, total: size, speed: 0, eta: null, error,
  added: now - ago - 5, finished: error ? null : now - ago,
});
queue.seed(saveJob(games[1], "Pokémon Emerald.sav", "upload", 32_768, 7_000));
queue.seed(saveJob(games[4], "Chrono Trigger.srm", "download", 8_192, 9_000));
queue.seed(saveJob(games[2], "Mario Kart 64.eep", "upload", 2_048, 600, "RomM did not answer in time. Your save is safe on this device."));
/** Settings › Library › "Allow deleting local files"; the mock library is RomM, so on. */
let allowDelete = true;
// Keep the preview's Home collection representative: these two downloaded games have an installed
// emulator selected, while the rest of the sample library still needs setup or a download.
choices.set("romm:2", "mgba");
choices.set("romm:6", "mgba");

/** Answers `cmd`, or `NOT_MINE` when it belongs to another part. */
export async function downloadsCommands<T>(cmd: string, args: any): Promise<T | typeof NOT_MINE> {
  switch (cmd) {
    case "download_settings":
      return { ...downloadSettings } as T;
    case "set_download_settings":
      downloadSettings = { ...args.settings };
      return { ...downloadSettings } as T;
    case "download_game": {
      const g = games.find((x) => x.id === args.id)!;
      queue.add(
        { id: g.id, title: g.name, subtitle: g.platform_name, kind: "game", steps: ["download", "install"], total: g.size },
        2_000_000 + Math.random() * 8_000_000,
      );
      return undefined as T;
    }
    case "list_downloads":
      return queue.list() as T;
    case "pause_download":
      queue.pause(args.id);
      return undefined as T;
    case "resume_download":
      queue.resume(args.id);
      return undefined as T;
    case "pause_all_downloads":
      queue.pauseAll();
      return undefined as T;
    case "resume_all_downloads":
      queue.resumeAll();
      return undefined as T;
    case "cancel_download":
      queue.cancel(args.id);
      return undefined as T;
    case "clear_finished_downloads":
      queue.clearFinished();
      return undefined as T;
    case "remove_game": {
      const g = games.find((x) => x.id === args.id)!;
      const rom = allowDelete && g.deletable && g.downloaded;
      if (rom) g.downloaded = false;
      const app = choices.get(args.id) ?? null;
      const shared = app !== null && [...choices].some(([game, other]) => game !== args.id && other === app);
      const stuck = app && !shared ? stuckSaves(false) : null;
      if (stuck) return { rom, app: null, would_lose: { app, why: stuck.why } } as T;
      if (app && !shared) installedApps.delete(app);
      return { rom, app: app && !shared ? app : null, would_lose: null } as T;
    }
    case "allow_delete_local":
      return allowDelete as T;
    case "set_allow_delete_local":
      allowDelete = args.allowed;
      return allowDelete as T;
    default:
      return NOT_MINE;
  }
}
