// Addons and the order they are asked in.
import type { AddonView, CoverQuery } from "../api";
import { emit, sleep, NOT_MINE } from "./core";
import { previewCovers, wallpaperArt } from "./games";

// Addons, as Settings > Addons shows them: covers and the Store's lists in one place.
type Kind = AddonView["provides"][number];
function sampleAddon(id: string, name: string, description: string, capabilities: AddonView["capabilities"], isDefault = true, entries = 0, provides: Kind[] = ["ports", "emulators"]): AddonView {
  return {
    id, name, version: "1.0.0", description, author: "Romora", homepage: null, license: "MIT", capabilities, hosts: [],
    enabled: true, default: isDefault, origin: isDefault ? `built-in:${id}` : "preview",
    report: { entries, skipped: 0, problems: [], refreshed_at: Math.floor(Date.now() / 1000) - 3_600, offline: false, error: null },
    problem: null, update_error: null, refresh_hours: 12,
    provides, fields: [],
  };
}
const wallpaperAddons: AddonView[] = [
  ["steamgriddb", "SteamGridDB", [["api-key", "API key"]]],
  ["igdb", "IGDB", [["client-id", "Twitch client ID"], ["client-secret", "Twitch client secret"]]],
  ["screenscraper", "ScreenScraper", [["dev-id", "Developer ID"], ["dev-password", "Developer password"], ["username", "Username"], ["password", "Password"]]],
].map(([id, name, fields]) => ({
  ...sampleAddon(id as string, name as string, "Landscape artwork for Home. Set up your credentials to enable this wallpaper source.", ["wallpapers"], true, 0, ["wallpapers"]),
  refresh_hours: null,
  fields: (fields as string[][]).map(([id, label]) => ({ id, label, kind: "secret" as const, value: "", set: false, required: true })),
}));
export const addons: AddonView[] = [
  ...wallpaperAddons,
  sampleAddon("romora", "Romora", "Romora's own hand-made data: how to set up emulators and ports no source describes (settings, launch details, BIOS places, save folders), and the few emulators no other source lists yet.", ["catalog", "profiles"], true, 64, ["emulators"]),
  { ...sampleAddon("es-de", "ES-DE", "How to start games in emulators, from ES-DE's systems and find rules: launch arguments, Android apps and intents.", ["profiles"], true, 25, []), },
  sampleAddon("obtainium-emulators", "Obtainium Emulation Pack", "Android emulators from GitHub.", ["catalog"], true, 25, ["emulators"]),
  { ...sampleAddon("quiver", "Quiver", "Ports and emulators from Quiver's public catalog, with verified releases.", ["catalog", "releases"], true, 2_310), },
  {
    ...sampleAddon("recomplauncher", "RecompLauncher", "Recompilations and native ports from RecompLauncher's catalog, with their setup profiles.", ["catalog", "profiles"], true, 2_270, ["ports"]),
    report: { entries: 2_270, skipped: 0, problems: [], refreshed_at: Math.floor(Date.now() / 1000) - 90_000, offline: true, error: "recomplauncher.com could not be reached" },
  },
  sampleAddon("retrobios", "RetroBIOS BIOS List", "Known good BIOS and firmware dumps per console and where emulators read them. Information only: it never downloads a BIOS.", ["profiles"], true, 130, []),
  sampleAddon("scoop-emulators", "Scoop Emulators", "Windows emulators, each with a checked download.", ["catalog", "releases"], true, 36, ["emulators"]),
  { ...sampleAddon("app-icons", "App Icons", "Icons for emulators whose list gives none: from IzzyOnDroid and F-Droid by Android app id, else the avatar of the GitHub organisation named after the project.", ["icons"], true, 0, ["icons"]), refresh_hours: null },
  { ...sampleAddon("libretro-thumbnails", "Libretro Thumbnails", "Box art and title screens for games that have none, found by console and game name on libretro's thumbnail server.", ["covers"], true, 0, ["covers"]), refresh_hours: null },
];
/** Per kind, who is asked first (Settings › Store for ports and emulators, Library for games and BIOS, Appearance for covers). */
const kindOrder: Record<string, string[]> = {};
const builtinOrder: Record<string, { id: string; name: string }[]> = {
  roms: [{ id: "legacy", name: "romm.home.lan" }],
  bios: [{ id: "romm", name: "RomM" }, { id: "folder", name: "BIOS folder" }],
  artwork: [{ id: "local", name: "Beside the game file" }, { id: "romm", name: "RomM" }, { id: "online", name: "Libretro Thumbnails" }],
};
function orderFor(kind: Kind): { id: string; name: string }[] {
  if (builtinOrder[kind]) {
    const coversOn = addons.some((a) => a.enabled && a.capabilities.includes("covers"));
    return builtinOrder[kind].filter((x) => kind !== "artwork" || x.id !== "online" || coversOn);
  }
  const ids = addons.filter((a) => a.enabled && a.provides.includes(kind)).map((a) => a.id);
  const known = (kindOrder[kind] ?? []).filter((id) => ids.includes(id));
  kindOrder[kind] = [...known, ...ids.filter((id) => !known.includes(id))];
  return kindOrder[kind].map((id) => ({ id, name: addons.find((a) => a.id === id)!.name }));
}
function moveIn(kind: Kind, id: string, up: boolean) {
  const shown = orderFor(kind).map((x) => x.id);
  const i = shown.indexOf(id);
  const other = shown[up ? i - 1 : i + 1];
  if (i < 0 || other === undefined) return;
  if (builtinOrder[kind]) {
    const list = builtinOrder[kind];
    const a = list.findIndex((x) => x.id === id), b = list.findIndex((x) => x.id === other);
    [list[a], list[b]] = [list[b], list[a]];
  } else {
    const list = kindOrder[kind];
    [list[i], list[i + (up ? -1 : 1)]] = [list[i + (up ? -1 : 1)], list[i]];
  }
}
const addonViews = () => addons.map((a) => ({ ...a, report: { ...a.report }, fields: a.fields.map((f) => ({ ...f })) }));
const addonView = (id: string) => addonViews().find((a) => a.id === id)!;

/** Answers `cmd`, or `NOT_MINE` when it belongs to another part. */
export async function addonsCommands<T>(cmd: string, args: any): Promise<T | typeof NOT_MINE> {
  switch (cmd) {
    case "addons_list":
    case "addons_refresh":
      return addonViews() as T;
    case "addon_set_enabled":
      addons.find((a) => a.id === args.id)!.enabled = args.on;
      emit("catalog-changed", undefined);
      return addonViews() as T;
    case "addon_check": {
      await sleep(500);
      const a = addons.find((x) => x.id === args.id)!;
      const missing = a.fields.find((f) => f.required && !f.set);
      return (missing ? { ok: false, message: `Fill in ${missing.label} first` } : { ok: true, message: a.capabilities.includes("wallpapers") ? "Connected: wallpaper source is ready" : `Working: ${a.report.entries} entries` }) as T;
    }
    case "addon_order":
      return orderFor(args.kind) as T;
    case "addon_order_move":
      moveIn(args.kind, String(args.id), !!args.up);
      emit("catalog-changed", undefined);
      return orderFor(args.kind) as T;
    case "addon_preview":
    case "addon_install": {
      const from = String(args.from ?? "").trim();
      const file = /\.(zip|json)$/i.test(from) && !from.startsWith("https://");
      if (!file && !/^(https:\/\/|[\w.-]+\/[\w.-]+)/.test(from)) throw "Give a repository (owner/repo), an addon.json link or a file";
      const parts = from.split(/[\\/]/).filter(Boolean);
      const id = (from.endsWith("addon.json") ? parts[parts.length - 2] : parts.pop()!.replace(/\.(json|zip)$/i, "")).toLowerCase().replace(/[^a-z0-9-]/g, "-") || "addon";
      const known: Record<string, string> = {};
      if (cmd === "addon_preview")
        return { id, name: id, version: "1.0.0", description: "An Addon from " + from, author: "", capabilities: ["catalog"], hosts: ["example.org"], compatible: { Ok: null }, replaces: addons.find((a) => a.id === id)?.version ?? null } as T;
      const about: Record<string, string> = {};
      const a = sampleAddon(id, known[id] ?? id, about[id] ?? "An Addon from " + from, ["catalog"], false, 0, ["ports"]);
      addons.push(a);
      return addonViews().find((a) => a.id === id) as T;
    }
    case "addon_wallpapers":
      return orderFor("wallpapers").filter(({ id }) => addons.find((a) => a.id === id)!.fields.every((f) => f.set))
        .map(({ id }) => wallpaperArt(id, args.query.title)) as T;
    case "addon_covers":
      return (args.queries as CoverQuery[]).map(previewCovers) as T;
    case "addon_removal_impact":
      return (args.id === "quiver" ? ["DuckStation"] : []) as T;
    case "addon_remove": {
      const i = addons.findIndex((a) => a.id === args.id);
      if (i >= 0) addons.splice(i, 1);
      emit("catalog-changed", undefined);
      return addonViews() as T;
    }
    case "addon_set_field": {
      const f = addons.find((x) => x.id === args.id)!.fields.find((x) => x.id === args.field)!;
      if (f.kind === "secret") [f.value, f.set] = ["", args.value !== ""];
      else [f.value, f.set] = [args.value, args.value !== ""];
      emit("catalog-changed", undefined);
      return addonView(args.id) as T;
    }
    case "addon_directory": {
      const raw = (id: string) => `https://raw.githubusercontent.com/ensapra/romora/main/addons/${id}/addon.json`;
      return [
        { id: "quiver", name: "Quiver", description: "Ports and emulators from Quiver's public catalog.", version: "1.1.0", from: raw("quiver"), capabilities: ["catalog", "releases"], lists: true, problem: null },
        { id: "steamgriddb", name: "SteamGridDB", description: "Wide hero artwork for Home. Needs an API key.", version: "1.0.0", from: raw("steamgriddb"), capabilities: ["wallpapers"], lists: false, problem: null },
                { id: "future-source", name: "Future source", description: "Needs a newer Romora.", version: "2.0.0", from: raw("future-source"), capabilities: ["catalog"], lists: true, problem: "Needs Romora 0.3.0 or newer" },
      ] as T;
    }
    case "set_source_choice":
      return undefined as T;
    default:
      return NOT_MINE;
  }
}
