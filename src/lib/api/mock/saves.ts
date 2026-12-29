// Saves: on RomM, on this device, playthroughs, conflicts and backups.
import { emit, sleep, now, NOT_MINE } from "./core";
import { games } from "./sampleGames";
import { storeItems } from "./sampleStore";
import { savedSetup, store, setup, rommDown } from "./setup";
import { queue } from "./downloads";
import { choices } from "./play";
import { showcase } from "./showcase";

const backups = showcase ? [] : [
  { id: "2/a/1", game_id: "romm:2", game: "Pokémon Emerald", file_name: "Pokémon Emerald.sav", origin: "device", created: now - 7_200, size: 32_768 },
  { id: "2/b/1", game_id: "romm:2", game: "Pokémon Emerald", file_name: "Pokémon Emerald.SaveRAM", origin: "device", created: now - 86_400, size: 131_072 },
  { id: "2/a/3", game_id: "romm:2", game: "Pokémon Emerald", file_name: "Pokémon Emerald.sav", origin: "romm", created: now - 86_400 * 5, size: 32_768 },
  { id: "5/a/1", game_id: "romm:5", game: "Chrono Trigger", file_name: "Chrono Trigger.srm", origin: "romm", created: now - 86_400 * 2, size: 8_192 },
  { id: "2/a/2", game_id: "romm:2", game: "Pokémon Emerald", file_name: "Pokémon Emerald.sav", origin: "device", created: now - 86_400 * 3, size: 32_768 },
];
/** Sample games whose latest save is on RomM but not on this device yet, until synced. */
export const savesNotHere = new Set(showcase ? [] : ["romm:2", "romm:7"]);
let backupsPerSave = 10;
let saveConversion = "ask";
/** Preview: which copy of a game's save the player switched to. */
const usedSave: Record<string, string> = {};
const mockConflict = {
  game_id: "romm:2",
  game: "Pokémon Emerald",
  file_name: "Pokémon Emerald.sav",
  device_modified: now - 3_600,
  romm_modified: now - 5_400,
};
/** Preview: each RomM game's playthroughs, made on first look. */
const mockPlays: Record<string, { id: string; label: string; saved_at: number | null; versions: number; active: boolean; saves: { id: number; file_name: string; size: number; updated_at: string; current: boolean }[] }[]> = {};
/** Preview (when `romora-preview-conflict` is set in localStorage): Pokémon Emerald's save
 * changed here and on RomM until the player picks one. */
let mockConflictOpen = typeof localStorage !== "undefined" && localStorage.getItem("romora-preview-conflict") === "1";

/** Answers `cmd`, or `NOT_MINE` when it belongs to another part. */
export async function savesCommands<T>(cmd: string, args: any): Promise<T | typeof NOT_MINE> {
  switch (cmd) {
    case "list_saves": {
      if (showcase) return [] as T;
      const hour = 3_600_000;
      const list = games
        .map((g, i) => ({ g, i }))
        .filter(({ i }) => [1, 2, 4, 7, 10].includes(i))
        .map(({ g, i }, n) => ({
          game_id: g.id,
          game: g.name,
          platform: g.platform_name,
          file_name: `${g.name}.${g.platform === "gba" ? "sav" : "srm"}`,
          emulator: ["mgba", "ares", "snes9x", "duckstation", "duckstation"][n],
          size: 32_768 * (n + 1),
          updated_at: new Date(Date.now() - (n * 30 + 2) * hour - i * 1000).toISOString(),
          in_use: true,
          choices: 1,
        }));
      // One game also has an older copy from another emulator, to show choosing between them.
      const first = list[0];
      if (first) {
        const stem = first.file_name.replace(/\.[^.]+$/, "");
        const other = usedSave[first.game_id] === `${stem}.SaveRAM`;
        const copy = { ...first, file_name: `${stem}.SaveRAM`, emulator: "bizhawk", size: 131_072, choices: 2, in_use: other };
        first.choices = 2;
        first.in_use = !other;
        if (other) copy.updated_at = new Date(Date.now() - 60_000).toISOString();
        else copy.updated_at = new Date(Date.parse(first.updated_at) - 10 * hour).toISOString();
        list.push(copy);
        list.sort((a, b) => b.updated_at.localeCompare(a.updated_at));
      }
      const only = games.find((g) => g.save_only)!;
      list.push({ game_id: only.id, game: only.name, platform: only.platform_name, file_name: "Pokemon FireRed.sav", emulator: "mgba", size: 131_072, updated_at: new Date(Date.now() - 60 * 86_400_000).toISOString(), in_use: true, choices: 1 });
      // A new playthrough starts empty, on this device too.
      const empty = (id: string) => mockPlays[id]?.some((p) => p.active && !p.saved_at);
      return list.filter((s) => (!args.id || s.game_id === args.id) && !empty(s.game_id)) as T;
    }
    case "use_save": {
      await sleep(600);
      usedSave[args.id] = args.fileName;
      const report = { uploaded: [`${args.fileName}`], downloaded: [], conflicts: [], errors: [], superseded: [] };
      emit("saves-synced", report);
      return report as T;
    }
    case "sync_settings":
      return { backups_per_file: backupsPerSave, save_conversion: saveConversion } as T;
    case "set_backups_per_save":
      backupsPerSave = args.count;
      return undefined as T;
    case "set_save_conversion":
      saveConversion = args.choice;
      return undefined as T;
    case "save_conversion": {
      // Preview: GBA saves are mGBA's; playing with another emulator picked asks to convert.
      const g = games.find((x) => x.id === args.id);
      const pick = storeItems.find((i) => i.id === (args.option ?? choices.get(args.id)));
      if (!g || g.platform !== "gba" || !pick || pick.kind !== "emulator" || /mgba/i.test(pick.name)) return null as T;
      return { from_file: `${g.name}.sav`, to_file: `${g.name}.SaveRAM`, converts: true, emulator: pick.name } as T;
    }
    case "list_save_backups":
      return backups as T;
    case "clear_save_backups": {
      const total = { files: backups.length, bytes: backups.reduce((n, b) => n + b.size, 0) };
      if (args.delete) {
        backups.length = 0;
        emit("saves-synced", { uploaded: [], downloaded: [], conflicts: [], errors: [] });
      }
      return total as T;
    }
    case "save_programs":
      return Object.fromEntries((args.files as string[]).map((f) => [f, /\.SaveRAM$/.test(f) ? "BizHawk" : /\.sav$/.test(f) ? "mGBA" : "ares"])) as T;
    case "refresh_saves":
    case "sync_game_saves": {
      await sleep(900);
      if (rommDown()) throw rommDown();
      // Saves that were not here come down through Downloads, like the real sync.
      const pulled = savesNotHere.has(String(args.id)) ? [String(args.id)] : [];
      for (const id of pulled) {
        const g = games.find((x) => x.id === id)!;
        const file = `${g.name}.${g.platform === "gba" ? "sav" : "srm"}`;
        queue.add({ id: `save:${id}/${file}`, title: g.name, subtitle: file, kind: "save", steps: ["download"], total: 32_768 }, 40_000);
      }
      savesNotHere.delete(String(args.id));
      const report = {
        uploaded: [],
        downloaded: pulled,
        conflicts: mockConflictOpen && args.id === mockConflict.game_id ? [mockConflict] : [],
        errors: [],
      };
      emit("saves-synced", report);
      return report as T;
    }
    case "playthroughs": {
      if (localStorage.getItem("romora-preview-no-playthroughs") === "1") return null as T;
      if (!String(args.id).startsWith("romm:")) return null as T;
      const list = (mockPlays[args.id] ??= [
        { id: "c-default", label: "default", saved_at: now - 3_600, versions: 4, active: true, saves: [{ id: 1, file_name: "Game.sav", size: 8192, updated_at: new Date((now - 3600) * 1000).toISOString(), current: true }] },
      ]);
      // Preview: RomM failing (`all`), or giving no history (`history`), and an answer from now
      // that only arrives later (`slow`; `taken` once it has been read).
      const trouble = localStorage.getItem("romora-preview-playthroughs");
      if (trouble === "all") throw "RomM didn't answer in time";
      const answer = list.map((p) => ({ ...p, ...(trouble === "history" && { saves: p.saves.filter((s) => s.current), problem: "RomM answered 500" }) }));
      if (trouble === "slow") {
        localStorage.setItem("romora-preview-playthroughs", "taken");
        await sleep(2_500);
      }
      return answer as T;
    }
    case "use_playthrough":
    case "new_playthrough": {
      await sleep(400);
      const list = (mockPlays[args.id] ??= [{ id: "c-default", label: "default", saved_at: now - 3_600, versions: 4, active: true, saves: [{ id: 1, file_name: "Game.sav", size: 8192, updated_at: new Date((now - 3600) * 1000).toISOString(), current: true }] }]);
      if (cmd === "new_playthrough" && !list.some((p) => p.label === args.label)) list.push({ id: `c-${list.length}`, label: args.label, saved_at: null, versions: 0, active: false, saves: [] });
      const pick = cmd === "new_playthrough" ? list.find((p) => p.label === args.label)!.id : args.channel;
      for (const p of list) p.active = p.id === pick;
      const report = { uploaded: [], downloaded: [], conflicts: [], errors: [] };
      emit("saves-synced", report);
      return report as T;
    }
    case "settle_unused_saves":
      localStorage.removeItem("romora-preview-unused-save");
      return { uploaded: [], downloaded: [], conflicts: [], errors: [] } as T;
    case "check_saves": {
      await sleep(300);
      // Preview: a save that isn't used yet, beside progress (`progress`), several (`several`)
      // or one the program can't use (`unfit`).
      const unusedSave = localStorage.getItem("romora-preview-unused-save");
      if (unusedSave) {
        const file = (file_name: string, ago: number, fits = "yes") => ({ file_name, saved_at: now - ago, fits });
        const files = unusedSave === "several" ? [file("Switch save.zip", 3_600), file("old.zip", 864_000)] : [file("my save.zip", 86_400, unusedSave === "unfit" ? "no" : "yes")];
        return { game_id: args.id, when: "before_play", unreachable: null, sign_in: false, has_save: true, conflicts: [], gone_from_romm: [], program: "Longshot", unused: { files, current_at: unusedSave === "progress" ? now - 7_200 : null } } as T;
      }
      const gone = rommDown();
      if (gone) return { game_id: args.id, when: "before_play", unreachable: gone, sign_in: /sign/i.test(gone), has_save: true, conflicts: [], gone_from_romm: [] } as T;
      const open = mockConflictOpen && args.id === mockConflict.game_id;
      return { game_id: args.id, when: "before_play", unreachable: null, sign_in: false, has_save: true, conflicts: open ? [mockConflict] : [], gone_from_romm: [] } as T;
    }
    case "resolve_save_conflict":
      if (args.id === mockConflict.game_id) mockConflictOpen = false;
    // falls through
    case "import_save":
    case "restore_save_backup": {
      await sleep(600);
      const report = { uploaded: [], downloaded: [], conflicts: [], errors: [] };
      emit("saves-synced", report);
      return report as T;
    }
    case "set_save_target":
      store({ ...savedSetup(), source: setup().source, url: setup().romm_url, username: setup().username, saveTarget: args.target });
      return undefined as T;
    case "save_compat": {
      // The showcase's games have no save that another way to play couldn't use.
      if (showcase) return { file: null, options: {} } as T;
      // Preview: every game has a battery save; the first emulator reads it, the others can
      // convert it, ports don't.
      const ids: string[] = args.options ?? [];
      const kind = (id: string) => storeItems.find((i) => i.id === id)?.kind;
      const firstEmu = ids.find((id) => kind(id) === "emulator");
      const options = Object.fromEntries(ids.map((id) => [id, id === firstEmu ? "works" : kind(id) === "port" ? "new" : "converts"]));
      return { file: "Game.sav", options } as T;
    }
    default:
      return NOT_MINE;
  }
}
