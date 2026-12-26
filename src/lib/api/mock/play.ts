// Ways to play, getting a game ready, and playing it.
import type { StoreItem } from "../api";
import { emit, sleep, NOT_MINE } from "./core";
import { games } from "./sampleGames";
import { appsCommands } from "./apps";
import { downloadGame } from "./downloads";
import { installedApps, storeItems } from "./sampleStore";
import { base, folders } from "./settings";
import { favourites, raUser, raNames } from "./accounts";
import { showcase } from "./showcase";

/** Games whose port starts straight in (Skip to game). */
const skipToGame = new Set<string>();
function playOptions(platform: string, title: string) {
  const norm = (str: string) => str.toLowerCase().replace(/[^a-z0-9]/g, "");
  const found = storeItems.filter((i) =>
    i.kind === "emulator" ? i.systems.includes(platform) : i.games.some((g) => g.platform === platform && norm(g.title) === norm(title)),
  );
  const weighted = (i: StoreItem) => (i.rating ? (i.rating.score * (i.rating.count ?? 0) + 15) / ((i.rating.count ?? 0) + 5) : 3);
  const mine = (id: string) => (favourites.has(id) ? 0 : 1);
  return found
    .sort((a, b) => mine(a.id) - mine(b.id) || weighted(b) - weighted(a))
    .map((i, n) => ({
      id: i.id,
      name: i.name,
      kind: i.kind,
      method: i.method,
      rating: i.rating,
      recommended: n === 0,
      favourite: favourites.has(i.id),
      support: i.support,
      addon: i.sources?.[0]?.addon_name,
      saves:
        i.id === "melonds"
          ? { state: "not_synced" as const, reason: "Romora doesn't know where it keeps saves on this system yet, so they stay on this device." }
          : { state: "synced" as const },
    }));
}
export const choices = new Map<string, string>();
let running: string | null = null;

/** Answers `cmd`, or `NOT_MINE` when it belongs to another part. */
export async function playCommands<T>(cmd: string, args: any): Promise<T | typeof NOT_MINE> {
  switch (cmd) {
    case "setup_game": {
      await sleep(1400);
      // The preview has no PlayStation BIOS, so setting up a PlayStation game stops there.
      const g = games.find((x) => x.id === args.id)!;
      if (showcase || g.platform !== "psx") return null as T;
      return {
        emulator: "DuckStation",
        system: "psx",
        missing: [{ name: "PlayStation BIOS", files: ["scph5501.bin", "scph1001.bin", "scph7001.bin"], hint: "Any one of these, for US games" }],
        folder: `${base}\\bios\\psx`,
        sign_in: false,
        message: "DuckStation needs a PlayStation BIOS to play this game. It isn't in your BIOS folder or on your RomM server.",
      } as T;
    }
    case "create_desktop_shortcuts":
      return { folder: "C:\\Users\\you\\Desktop", written: args.games.length, kept: [] } as T;
    case "create_shortcuts":
      return { folder: folders.shortcuts ?? "C:\\Users\\you\\Desktop", written: args.games.length, kept: [] } as T;
    case "take_launch_request":
      return null as T;
    case "show_main_window":
    case "play_window_done":
      return undefined as T;
    case "play_window_state":
      return null as T;
    case "prepare_game": {
      if (args.option) choices.set(args.id, args.option);
      const g = games.find((x) => x.id === args.id)!;
      if (!g.downloaded) downloadGame(g);
      if (args.option && !installedApps.has(args.option)) void appsCommands("install_app", { id: args.option });
      return undefined as T;
    }
    case "game_setups": {
      const out: Record<string, { option: string; kind: string; installed: boolean }> = {};
      for (const [id, option] of choices) {
        const item = storeItems.find((s) => s.id === option);
        if (item) out[id] = { option, kind: item.kind, installed: installedApps.has(option) };
      }
      return out as T;
    }
    case "game_choice":
      return (choices.get(args.id) ?? null) as T;
    case "set_game_choice":
      choices.set(args.id, args.option);
      return undefined as T;
    case "game_skip_to_game":
      return skipToGame.has(args.id) as T;
    case "set_game_skip_to_game":
      if (args.skip) skipToGame.add(args.id);
      else skipToGame.delete(args.id);
      return undefined as T;
    case "running_game":
      return running as T;
    case "open_bios_folder":
    case "open_game_folder":
      return undefined as T;
    case "play_game": {
      if (running) throw running === args.id ? "This game is already running" : "Another game is still running";
      const g = games.find((x) => x.id === args.id)!;
      const opts = playOptions(g.platform, g.name);
      const using = opts.find((o: any) => o.id === choices.get(g.id)) ?? opts[0];
      if (!using) throw `Nothing in the catalog plays ${g.platform} games on this device yet`;
      // Like the app: playing remembers the way it was played.
      choices.set(g.id, using.id);
      const status = (stage: string, extra: object = {}) =>
        emit("game-status", { id: g.id, stage, with: using.name, message: null, minutes: null, ...extra });
      // The preview has no PlayStation BIOS, so those games show the setup prompt.
      if (using.id === "duckstation" && !showcase) {
        status("preparing");
        setTimeout(
          () =>
            status("failed", {
              message:
                "DuckStation needs a PlayStation BIOS (for example scph5501.bin for US games) to play this game. Put it in ~/Romora/bios/psx or add it to your RomM server's firmware, then press Play again.",
              missing_bios: {
                emulator: "DuckStation",
                system: "psx",
                missing: [{ name: "a PlayStation BIOS", files: ["*.bin"], hint: "for example scph5501.bin for US games" }],
                folder: "~/Romora/bios/psx",
                sign_in: false,
                message: "DuckStation needs a PlayStation BIOS to play this game. It isn't in your BIOS folder or on your RomM server.",
              },
            }),
          500,
        );
        return undefined as T;
      }
      running = g.id;
      status("preparing");
      setTimeout(() => status("syncing"), 600);
      setTimeout(() => status("running"), 1200);
      setTimeout(() => status("syncing"), 7000);
      const unlock = raUser ? `Achievement unlocked: ${raNames[0][0]}` : null;
      setTimeout(() => ((running = null), status("finished", { minutes: 0, message: unlock })), 7800);
      return undefined as T;
    }
    case "play_options":
      return playOptions(args.platform, args.title) as T;
    default:
      return NOT_MINE;
  }
}
