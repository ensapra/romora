// This device: folders, windows, updates, pickers and bug reports.
import type { ArtScreen, WindowMode } from "../api";
import { emit, sleep, NOT_MINE } from "./core";
import { games } from "./sampleGames";
import { installedApps, storeItems } from "./sampleStore";
import { githubLogin } from "./accounts";

let windowMode: WindowMode = "fullscreen";
/** `?twoscreens` pretends to be a handheld with two screens. */
let artOn: ArtScreen = "main";
let prereleases = false;
let picks = 0;
export function pickFolder(): Promise<string | null> {
  picks++;
  return Promise.resolve(picks === 1 ? "D:\\Games\\ROMs" : `E:\\Romora\\Folder ${picks}`);
}
export function pickSaveFile(): Promise<string | null> {
  return Promise.resolve("C:\\Users\\you\\Documents\\Game.sav");
}
export function pickAddonFile(): Promise<string | null> {
  return Promise.resolve("C:\\Users\\you\\Downloads\\my-addon.zip");
}
export const base = "C:\\Users\\you\\AppData\\Roaming\\com.ensapra.romora";
export const folders: Record<string, string | null> = { roms: null, saves: null, emulators: null, recomps: null, bios: null, shortcuts: null };
function folderList() {
  const sizes: Record<string, number> = {
    roms: games.filter((g) => g.downloaded).reduce((n, g) => n + g.size, 0),
    saves: 1_200_000,
    bios: 2_400_000,
    emulators: [...installedApps.keys()].filter((id) => storeItems.find((s) => s.id === id)?.kind === "emulator").length * 61_000_000,
    recomps: [...installedApps.keys()].filter((id) => storeItems.find((s) => s.id === id)?.kind === "port").length * 61_000_000,
    shortcuts: 4_000,
  };
  // Shortcuts default to the Desktop itself, like on Windows and Linux.
  const fallback = (place: string) => (place === "shortcuts" ? "C:\\Users\\you\\Desktop" : `${base}\\${place}`);
  return Object.entries(folders).map(([place, path]) => ({
    place,
    path: path ?? fallback(place),
    default_path: fallback(place),
    is_default: path === null,
    size: sizes[place],
  }));
}

/** Answers `cmd`, or `NOT_MINE` when it belongs to another part. */
export async function settingsCommands<T>(cmd: string, args: any): Promise<T | typeof NOT_MINE> {
  switch (cmd) {
    case "platform_info": {
      const ua = typeof navigator === "undefined" ? "" : navigator.userAgent;
      const os = /android/i.test(ua) ? "android" : /iphone|ipad|ipod/i.test(ua) ? "ios" : /windows/i.test(ua) ? "windows" : /mac/i.test(ua) ? "macos" : /linux/i.test(ua) ? "linux" : "unknown";
      return { os, arch: "wasm32", catalog_id: "preview", capabilities: { window_controls: false, app_updates: "unavailable", storage_folder_selection: false, library_folder_selection: true, managed_app_installation: false, session_completion: "unavailable" } } as T;
    }
    case "android_pick_tree":
      return null as T;
    case "download_apk_update":
    case "install_apk_update":
    case "check_app_update":
    case "check_apk_update":
      throw new Error("App updates are unavailable in the preview.");
    case "system_insets":
      return { top: 0, right: 0, bottom: 0, left: 0 } as T;
    case "second_screen": {
      const available = location.search.includes("twoscreens");
      return { available, art_on: available ? artOn : "off" } as T;
    }
    case "screen_fit":
      return { width: 0, density: 0 } as T;
    case "set_art_screen":
      artOn = args.screen;
      return undefined as T;
    case "show_game_art":
      // For the UI tests: what the other screen would show.
      (window as any).__gameArt = args.art;
      return undefined as T;
    case "raise_game_art":
    case "game_art_back":
      return undefined as T;
    case "prereleases":
      return prereleases as T;
    case "set_prereleases":
      prereleases = args.on;
      return undefined as T;
    case "window_mode":
      return windowMode as T;
    case "set_window_mode":
      windowMode = args.mode;
      return undefined as T;
    case "storage_usage": {
      const roms = games.filter((g) => g.downloaded).reduce((n, g) => n + g.size, 0);
      return { roms, apps: installedApps.size * 61_000_000, saves: 2_300_000, covers: 3_400_000, free: 212_000_000_000, total: 512_000_000_000 } as T;
    }
    case "storage_folders":
      return folderList() as T;
    case "set_storage_folder": {
      const total = folderList().find((f) => f.place === args.place)!.size;
      for (let i = 1; i <= 10 && total > 0; i++) {
        await sleep(120);
        emit("move-progress", { place: args.place, done: (total * i) / 10, total });
      }
      folders[args.place] = args.path;
      if (args.place === "roms") emit("games-changed", undefined);
      return { folders: folderList(), kept: args.moveFiles && args.place === "roms" ? ["snes/Chrono Quest.sfc"] : [] } as T;
    }
    case "log_from_ui":
      return undefined as T;
    case "bug_report_preview": {
      if (!String(args.title).trim()) throw "Add a short title";
      if (!String(args.description).trim()) throw "Say what went wrong";
      const steps = String(args.steps).trim() ? `### Steps to reproduce\n\n${String(args.steps).trim()}\n\n` : "";
      const log = args.includeLogs
        ? "\n<details><summary>Log (last 3 lines)</summary>\n\n```text\n" +
          "2026-12-03T21:58:44.120Z INFO  romora_lib: Romora 0.3.0 started on Windows 11 (x86_64)\n" +
          "2026-12-03T21:59:02.004Z INFO  launcher: game 42: Running with duckstation\n" +
          "2026-12-03T22:01:10.551Z WARN  ui: sync_game_saves failed: Could not reach <romm server>\n```\n\n</details>\n"
        : "";
      return {
        title: String(args.title).trim(),
        body:
          `<!-- romora-in-app-report -->\n### What happened\n\n${String(args.description).trim()}\n\n${steps}` +
          "### System\n\n| | |\n| --- | --- |\n| Romora | preview |\n| System | Windows 11 (x86_64) |\n| Library | RomM |\n" +
          "| Saves | Synced with RomM, conflicts: KeepNewest |\n| Installed | duckstation v0.1-9226 |\n" +
          log +
          "\n_Sent from Romora's bug report. Passwords, tokens, server addresses, user names and home folders were removed before sending._\n",
        log_lines: args.includeLogs ? 3 : 0,
        login: githubLogin,
      } as T;
    }
    case "bug_report_send":
      if (!githubLogin) throw "Sign in with GitHub first";
      return { number: 123, url: "https://github.com/ensapra/romora/issues" } as T;
    case "bug_report_fallback":
      return {
        url: "https://github.com/ensapra/romora/issues/new?template=in-app-report.md&title=" + encodeURIComponent(args.title),
        file: "~/Downloads/romora-bug-report-2026-12-03-22-01-10.txt",
      } as T;
    case "open_bug_report_folder":
      return undefined as T;
    default:
      return NOT_MINE;
  }
}
