// Sample backend for the web preview. Nothing here talks to a real server.
import type { AddonView, AppVersion, CoverQuery, DownloadJob, ArtworkOption, Game, Installed, SetupState, SourceInfo, SourceTypeInfo, StoreItem, WindowMode } from "./api";
import { createQueue } from "./mockQueue";
import { consoleName } from "$lib/utils/consoles";


type Listener = (payload: any) => void;
const listeners: Record<string, Set<Listener>> = {};
const emit = (event: string, payload: unknown) => listeners[event]?.forEach((l) => l(payload));

export function on(event: string, cb: Listener): () => void {
  (listeners[event] ??= new Set()).add(cb);
  return () => listeners[event].delete(cb);
}

const KEY = "romora-preview-setup";
const SOURCES_KEY = "romora-preview-sources";
let memory: any = null;
function store(value: any) {
  memory = value;
  try {
    if (value) localStorage.setItem(KEY, JSON.stringify(value));
    else localStorage.removeItem(KEY);
  } catch {}
}
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

const sourceTypes: SourceTypeInfo[] = [
  { id: "romm", label: "RomM server", fields: [
    { id: "name", label: "Name (optional)", kind: "text", required: false },
    { id: "url", label: "Server address", kind: "text", required: true },
    { id: "username", label: "Username", kind: "text", required: true },
    { id: "password", label: "Password", kind: "password", required: true },
  ] },
  { id: "folder", label: "Local folder", fields: [
    { id: "name", label: "Name (optional)", kind: "text", required: false },
    { id: "path", label: "Folder", kind: "directory", required: true },
  ] },
];
function persistedSources(): SourceInfo[] {
  try {
    const stored = JSON.parse(localStorage.getItem(SOURCES_KEY) ?? "null");
    if (Array.isArray(stored)) return stored;
  } catch {}
  const current = setup();
  if (!current.source) return [];
  return [{
    id: "preview-primary", name: current.source === "romm" ? current.romm_url ?? "RomM server" : "Games folder",
    kind: current.source === "romm" ? "romm" : "folder", connected: true, error: null,
    path: current.local_path, url: current.romm_url,
  }];
}
function saveSources(sources: SourceInfo[]) {
  try { localStorage.setItem(SOURCES_KEY, JSON.stringify(sources)); } catch {}
}
const artworkChoices = new Map<string, string>();
const customArtwork = new Map<string, string>();

const palette = [
  ["#3ddc84", "#0e8a43"],
  ["#5b8def", "#243b73"],
  ["#f2a65a", "#8a4b12"],
  ["#e5596b", "#6e1a2a"],
  ["#a78bfa", "#3b2a73"],
  ["#2dd4bf", "#0f5f57"],
];

function coverArt(title: string, i: number): string {
  const [a, b] = palette[i % palette.length];
  const words = title.split(" ");
  const lines = [words.slice(0, 2).join(" "), words.slice(2).join(" ")].filter(Boolean);
  const text = lines
    .map((l, n) => `<text x="24" y="${236 + n * 30}" font-family="Segoe UI,Arial" font-size="24" font-weight="700" fill="#fff">${l}</text>`)
    .join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="264" height="352" viewBox="0 0 264 352">
    <defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs>
    <rect width="264" height="352" fill="url(#g)"/>
    <circle cx="${60 + (i * 47) % 150}" cy="${90 + (i * 31) % 60}" r="${50 + (i * 13) % 40}" fill="#fff" fill-opacity="0.14"/>
    <rect x="24" y="300" width="${40 + (i * 17) % 60}" height="6" rx="3" fill="#fff" fill-opacity="0.5"/>
    ${text}</svg>`;
  return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
}

// Real games, so the preview and README screenshots look like a real library. Box art is linked from
// libretro-thumbnails (as the app itself looks it up), never shipped; offline it falls back to `coverArt`.
const SN = "Nintendo_-_Super_Nintendo_Entertainment_System", GBA = "Nintendo_-_Game_Boy_Advance", N64 = "Nintendo_-_Nintendo_64";
const PS = "Sony_-_PlayStation", MD = "Sega_-_Mega_Drive_-_Genesis", GB = "Nintendo_-_Game_Boy";
const titles: [string, string, string, string, string][] = [
  ["Super Metroid", "snes", "Super Nintendo", SN, "Super Metroid (Japan, USA) (En,Ja)"],
  ["Pokémon Emerald", "gba", "Game Boy Advance", GBA, "Pokemon - Emerald Version (USA, Europe)"],
  ["Mario Kart 64", "n64", "Nintendo 64", N64, "Mario Kart 64 (USA)"],
  ["Crash Bandicoot", "psx", "PlayStation", PS, "Crash Bandicoot (USA)"],
  ["Chrono Trigger", "snes", "Super Nintendo", SN, "Chrono Trigger (USA)"],
  ["The Legend of Zelda: The Minish Cap", "gba", "Game Boy Advance", GBA, "Legend of Zelda, The - The Minish Cap (USA)"],
  ["The Legend of Zelda: Majora's Mask", "n64", "Nintendo 64", N64, "Legend of Zelda, The - Majora's Mask (USA)"],
  ["Spyro the Dragon", "psx", "PlayStation", PS, "Spyro the Dragon (USA)"],
  ["Sonic the Hedgehog 2", "genesis", "Sega Genesis", MD, "Sonic The Hedgehog 2 (World)"],
  ["Tetris", "gb", "Game Boy", GB, "Tetris (World) (Rev 1)"],
  ["Castlevania: Symphony of the Night", "psx", "PlayStation", PS, "Castlevania - Symphony of the Night (USA)"],
  ["Banjo-Kazooie", "n64", "Nintendo 64", N64, "Banjo-Kazooie (USA)"],
];
const boxArt = (i: number) =>
  titles[i]
    ? `https://raw.githubusercontent.com/libretro-thumbnails/${titles[i][3]}/master/Named_Boxarts/${encodeURIComponent(titles[i][4])}.png`
    : `https://raw.githubusercontent.com/libretro-thumbnails/${GBA}/master/Named_Boxarts/${encodeURIComponent("Pokemon - FireRed Version (USA, Europe)")}.png`;
// `?plainart` keeps the drawn covers, so UI tests never wait on the network.
const realArt = typeof location !== "undefined" && !location.search.includes("plainart");
const covers = new Map<number, Promise<string>>();
function cover(i: number): Promise<string> {
  const fallback = () => coverArt(games[i].name, i);
  if (!realArt) return Promise.resolve(fallback());
  if (!covers.has(i)) {
    covers.set(i, new Promise((done) => {
      const img = new Image();
      const timer = setTimeout(() => done(fallback()), 5000);
      img.onload = () => (clearTimeout(timer), done(img.src));
      img.onerror = () => (clearTimeout(timer), done(fallback()));
      img.src = boxArt(i);
    }));
  }
  return covers.get(i)!;
}

const DAY = 86_400;
/** Days since each sample game was last played; null = never. */
const playedDaysAgo = [5, 4, 20, null, 9, 3, 1, 30, 40, 12, 25, 45];

const games: Game[] = titles.map(([name, platform, platform_name], i) => ({
  id: `romm:${i + 1}`,
  name,
  platform,
  platform_name,
  size: [3, 16, 12, 512, 4, 16, 32, 640, 1, 1, 480, 16][i] * 1024 * 1024,
  cover: null,
  has_cover: true,
  downloaded: [0, 1, 4, 5, 6, 9].includes(i),
  deletable: true,
  last_played: playedDaysAgo[i] == null ? null : Math.floor(Date.now() / 1000 - playedDaysAgo[i]! * DAY),
}));
// A save on RomM whose game is not in the library: it shows in the library marked as a save.
games.push({
  id: "save:gba/Pokemon FireRed", name: "Pokémon FireRed", platform: "gba", platform_name: "Game Boy Advance",
  size: 0, cover: null, has_cover: true, downloaded: false, deletable: false,
  last_played: null, save_only: true,
});

let windowMode: WindowMode = "fullscreen";
/** Games whose port starts straight in (Skip to game). */
const skipToGame = new Set<string>();
let prereleases = false;

// What the libretro thumbnails covers Addon answers in the app (addons/libretro-thumbnails/covers.rhai),
// so previews show the same pictures. The preview has no Addon host.
const PREVIEW_SYSTEMS: Record<string, string> = {
  nes: "Nintendo - Nintendo Entertainment System", snes: "Nintendo - Super Nintendo Entertainment System", n64: "Nintendo - Nintendo 64",
  gb: "Nintendo - Game Boy", gbc: "Nintendo - Game Boy Color", gba: "Nintendo - Game Boy Advance", nds: "Nintendo - Nintendo DS",
  "3ds": "Nintendo - Nintendo 3DS", ngc: "Nintendo - GameCube", wii: "Nintendo - Wii", psx: "Sony - PlayStation", ps2: "Sony - PlayStation 2",
  psp: "Sony - PlayStation Portable", genesis: "Sega - Mega Drive - Genesis", sms: "Sega - Master System - Mark III", dc: "Sega - Dreamcast",
  saturn: "Sega - Saturn", tg16: "NEC - PC Engine - TurboGrafx 16",
};
function previewCovers(q: CoverQuery): string[] {
  if (!addons.some((a) => a.enabled && a.capabilities.includes("covers"))) return [];
  const system = PREVIEW_SYSTEMS[q.console];
  if (!system) return [];
  const folder = q.kind === "title" ? "Named_Titles" : q.kind === "snap" ? "Named_Snaps" : "Named_Boxarts";
  const regions = ["(USA)", "(USA, Europe)", "(World)", "(Europe)", "(Japan, USA)", "(Japan)"].slice(0, q.kind === "boxart" || !q.kind ? 3 : 6);
  const noIntro = (t: string) => {
    const [main, ...rest] = t.normalize("NFD").replace(/[\u0300-\u036f]/g, "").trim().split(/:\s+/);
    const moved = /^The\s/i.test(main) ? `${main.slice(4)}, The` : main;
    return [...new Set([[moved, ...rest].join(" - "), [main, ...rest].join(" - ")])];
  };
  const names = q.names?.length ? q.names : q.title ? noIntro(q.title).flatMap((n) => regions.map((r) => `${n} ${r}`)) : [];
  const file = (n: string) => n.replace(/[&*/:`<>?\\|"]/g, "_");
  return names.map((n) => `https://thumbnails.libretro.com/${encodeURIComponent(system)}/${folder}/${encodeURIComponent(file(n))}.png`);
}

// A dedicated landscape fixture: no cover or gameplay screenshot doubles as wallpaper.
function wallpaperArt(source: string, title: string) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080"><defs><linearGradient id="sky"><stop stop-color="#172746"/><stop offset="1" stop-color="#38817d"/></linearGradient></defs><rect width="1920" height="1080" fill="url(#sky)"/><circle cx="1450" cy="320" r="180" fill="#d5e4d8"/><path d="M0 1080L700 350 1100 900 1450 500 1920 1080" fill="#112b33"/><metadata>${source}: ${title.replace(/[<&]/g, "")}</metadata></svg>`;
  return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
}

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
const addons: AddonView[] = [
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
let downloadSettings = { max_downloads: 2, max_speed_mbps: 0, auto_update_apps: true };

// Versions per entry, kept while the page is open.
const versions = new Map<string, AppVersion[]>();
function versionsFor(id: string): AppVersion[] {
  if (!versions.has(id)) {
    const have = installedApps.get(id);
    const now = Math.floor(Date.now() / 1000);
    const list: AppVersion[] = [
      { version: "v1.3.0-nightly", channel: "nightly", published: now - DAY, size: 48_000_000, installed: false, current: false },
      { version: "v1.3.0-beta", channel: "prerelease", published: now - 4 * DAY, size: 48_000_000, installed: false, current: false },
      { version: "v1.2.2", channel: "stable", published: now - 9 * DAY, size: 48_000_000, installed: false, current: false },
      { version: "v1.2.1", channel: "stable", published: now - 60 * DAY, size: 47_000_000, installed: false, current: false },
      { version: "v1.2.0", channel: "stable", published: now - 90 * DAY, size: 47_000_000, installed: false, current: false },
      { version: "v1.1.0-beta", channel: "prerelease", published: now - 120 * DAY, size: 46_000_000, installed: false, current: false },
      { version: "v1.1.0", channel: "stable", published: now - 150 * DAY, size: 46_000_000, installed: false, current: false },
      { version: "v1.0.0", channel: "stable", published: now - 300 * DAY, size: 45_000_000, installed: false, current: false },
    ];
    if (have) {
      const v = list.find((x) => x.version === have.version) ?? list[list.push({ version: have.version, channel: "stable", published: null, size: null, installed: false, current: false }) - 1];
      v.installed = v.current = true;
    }
    versions.set(id, list);
  }
  return versions.get(id)!;
}
const now = Math.floor(Date.now() / 1000);
const backups = [
  { id: "2/a/1", game_id: "romm:2", game: "Pokémon Emerald", file_name: "Pokémon Emerald.sav", origin: "device", created: now - 7_200, size: 32_768 },
  { id: "2/b/1", game_id: "romm:2", game: "Pokémon Emerald", file_name: "Pokémon Emerald.SaveRAM", origin: "device", created: now - 86_400, size: 131_072 },
  { id: "2/a/3", game_id: "romm:2", game: "Pokémon Emerald", file_name: "Pokémon Emerald.sav", origin: "romm", created: now - 86_400 * 5, size: 32_768 },
  { id: "5/a/1", game_id: "romm:5", game: "Chrono Trigger", file_name: "Chrono Trigger.srm", origin: "romm", created: now - 86_400 * 2, size: 8_192 },
  { id: "2/a/2", game_id: "romm:2", game: "Pokémon Emerald", file_name: "Pokémon Emerald.sav", origin: "device", created: now - 86_400 * 3, size: 32_768 },
];
/** Sample games whose latest save is on RomM but not on this device yet, until synced. */
const savesNotHere = new Set(["romm:2", "romm:7"]);
let backupsPerSave = 10;
let saveConversion = "ask";
/** Preview: which copy of a game's save the player switched to. */
const usedSave: Record<string, string> = {};
let announcedSaves = false;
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

function savedSetup() {
  let saved: any = null;
  try {
    saved = JSON.parse(localStorage.getItem(KEY) ?? "null");
  } catch {
    saved = memory;
  }
  return saved;
}

function setup(): SetupState {
  let saved = savedSetup();
  let sourceState: any[] | null = null;
  try {
    const parsed = JSON.parse(localStorage.getItem(SOURCES_KEY) ?? "null");
    if (Array.isArray(parsed)) sourceState = parsed;
  } catch {}
  // `?demo` skips the welcome screen, for screenshots.
  if (!saved && location.search.includes("demo") && sourceState?.length !== 0) saved = { source: "romm", url: "https://romm.home.lan", username: "pau" };
  return {
    source: saved?.source ?? null,
    romm_url: saved?.url ?? null,
    username: saved?.username ?? null,
    local_path: saved?.path ?? null,
    download_dir: folders.roms ?? `${base}\\roms`,
    save_target: "folder",
    saves_romm_url: saved?.savesAccount?.url ?? null,
    saves_sync_supported: saved?.source === "romm" || !!saved?.savesAccount,
    saves_sync_disabled_reason: saved?.source === "romm" || saved?.savesAccount ? null : "Save sync needs a RomM sign-in.",
    can_pick_folder: true,
  };
}

function currentRommAccount(): { url: string; username: string } | null {
  const { romm_url: url, username } = setup();
  return url && username ? { url, username } : savedSetup()?.savesAccount ?? null;
}

/** Preview (when `romora-preview-old-apps` is set in localStorage): the emulators have an update. */
const appVersion = typeof localStorage !== "undefined" && localStorage.getItem("romora-preview-old-apps") === "1" ? "v1.2.1" : "latest";
const installedApps = new Map<string, Installed>([
  ["duckstation", { id: "duckstation", version: appVersion, file: "", path: "" }],
  ["mgba", { id: "mgba", version: appVersion, file: "", path: "" }],
  // Installed before Addons, under the id the old catalog used: the Library still shows and removes it.
  ["ares", { id: "ares", version: "v148", file: "", path: "" }],
]);

/** The version asked for of an app being installed, when not the newest. */
const askedVersion = new Map<string, string>();
const queue = createQueue(emit, (id) => {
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

const day = (n: number) => new Date(Date.now() - n * 86_400_000).toISOString().slice(0, 10);
const storeList: StoreItem[] = [
  { id: "zelda64recomp", method: "recomp", requires: null, name: "Zelda 64: Recompiled", kind: "port", description: "Majora's Mask as a native PC game, built by static recompilation.", homepage: null, systems: [], games: [{ platform: "n64", title: "The Legend of Zelda: Majora's Mask" }], added: day(200), popularity: 9400, source: { repo: "Zelda64Recomp/Zelda64Recomp" } },
  { id: "shipwright", method: "decomp", requires: null, aliases: ["SoH"], name: "Ship of Harkinian", kind: "port", description: "Native PC port of Ocarina of Time, built from the decompilation.", homepage: null, systems: [], games: [{ platform: "n64", title: "The Legend of Zelda: Ocarina of Time" }], added: day(320), popularity: 12800, source: { repo: "HarbourMasters/Shipwright" } },
  { id: "starship", method: "decomp", requires: null, name: "Starship", kind: "port", description: "Native PC port of Star Fox 64.", homepage: null, systems: [], games: [{ platform: "n64", title: "Star Fox 64" }], added: day(90), popularity: 3100, source: { repo: "HarbourMasters/Starship" } },
  { id: "banjorecomp", method: "recomp", requires: null, name: "Banjo: Recompiled", kind: "port", description: "Banjo-Kazooie as a native PC game, built by static recompilation.", homepage: null, systems: [], games: [{ platform: "n64", title: "Banjo-Kazooie" }], added: day(4), popularity: 1800, source: { repo: "BanjoRecomp/BanjoRecomp" } },
  { id: "mariokart64recomp", method: "recomp", requires: null, name: "Mario Kart 64: Recompiled", kind: "port", description: "Mario Kart 64 as a native PC game, built by static recompilation.", homepage: null, systems: [], games: [{ platform: "n64", title: "Mario Kart 64" }], added: day(2), popularity: 2600, pictures: { hero: "https://thumbnails.libretro.com/Nintendo%20-%20Nintendo%2064/Named_Snaps/Mario%20Kart%2064%20(USA).png", logo: "https://thumbnails.libretro.com/Nintendo%20-%20Nintendo%2064/Named_Logos/Mario%20Kart%2064%20(Europe).png" }, source: { repo: "sonicdcer/MarioKart64Recomp" } },
  { id: "perfect-dark", method: "decomp", requires: null, name: "Perfect Dark PC Port", kind: "port", description: "Native PC port of Perfect Dark, built from the decompilation.", homepage: null, systems: [], games: [{ platform: "n64", title: "Perfect Dark" }], added: day(150), popularity: 2200, source: { repo: "fgsfdsfgs/perfect_dark" } },
  { id: "sonic3air", method: "decomp", requires: null, name: "Sonic 3 A.I.R.", kind: "port", description: "Widescreen remaster of Sonic 3 & Knuckles, running on its own engine with the original game's data.", homepage: null, systems: [], games: [{ platform: "genesis", title: "Sonic 3 & Knuckles" }], added: day(260), popularity: 5600, source: { repo: "Eukaryot/sonic3air" } },
  { id: "dusklight", method: "decomp", requires: null, name: "Dusklight", kind: "port", description: "Twilight Princess on PC and mobile, with a variety of fixes and improvements.", homepage: null, systems: [], games: [{ platform: "ngc", title: "The Legend of Zelda: Twilight Princess" }], added: day(9), popularity: 4300, source: { repo: "TwilitRealm/dusklight" } },
  { id: "unleashedrecomp", method: "recomp", requires: null, name: "Unleashed Recompiled", kind: "port", description: "Sonic Unleashed as a native PC game, recompiled from the Xbox 360 version.", homepage: null, systems: [], games: [{ platform: "xbox360", title: "Sonic Unleashed" }], added: day(120), popularity: 6900, source: { repo: "hedge-dev/UnleashedRecomp" } },
  { id: "heylisten", method: "recomp", requires: null, name: "HeyListen", kind: "port", description: "Ocarina of Time recompiled from the GameCube release.", homepage: null, systems: [], games: [{ platform: "n64", title: "The Legend of Zelda: Ocarina of Time" }], added: day(5), popularity: 2100, source: { repo: "heylisten/heylisten" } },
  { id: "oot-reloaded", method: "decomp", requires: null, name: "Ocarina Reloaded", kind: "port", description: "An Ocarina of Time port whose newest release only has a build for another system.", homepage: null, systems: [], games: [{ platform: "n64", title: "The Legend of Zelda: Ocarina of Time" }], added: day(12), popularity: 300, source: { repo: "example/oot-reloaded" } },
  { id: "openjk", method: "runtime", requires: null, name: "OpenJK", kind: "port", description: "Jedi Academy and Jedi Outcast on modern systems.", homepage: null, systems: [], games: [{ platform: "win", title: "Star Wars Jedi Knight: Jedi Academy" }], added: day(500), popularity: 900, source: { repo: "JACoders/OpenJK" } },
  { id: "cdi-hotel", method: "decomp", requires: null, name: "Hotel Mario Port", kind: "port", description: "A native port of a CD-i classic.", homepage: null, systems: [], games: [{ platform: "philips-cd-i", title: "Hotel Mario" }], added: day(40), popularity: 150, source: { repo: "example/hotel-mario" } },
  { id: "duckstation", name: "DuckStation", kind: "emulator", method: null, requires: null, description: "Fast, accurate PlayStation emulator.", homepage: null, systems: ["psx"], games: [], art: "https://raw.githubusercontent.com/stenzek/duckstation/HEAD/scripts/appimage/org.duckstation.DuckStation.png", source: { repo: "stenzek/duckstation" }, added: day(400), popularity: 15200 },
  { id: "pcsx2", name: "PCSX2", kind: "emulator", method: null, requires: null, description: "PlayStation 2 emulator.", homepage: null, systems: ["ps2"], games: [], art: "https://raw.githubusercontent.com/PCSX2/pcsx2/HEAD/bin/resources/icons/AppIconLarge.png", source: { repo: "PCSX2/pcsx2" }, added: day(400), popularity: 13900 },
  { id: "mgba", name: "mGBA", kind: "emulator", method: null, requires: null, description: "Game Boy Advance, Game Boy and Game Boy Color emulator.", homepage: null, systems: ["gba", "gb", "gbc"], games: [], art: "https://raw.githubusercontent.com/mgba-emu/mgba/HEAD/res/mgba-256.png", source: { repo: "mgba-emu/mgba" }, added: day(400), popularity: 8700 },
  { id: "melonds", name: "melonDS", kind: "emulator", method: null, requires: null, description: "Nintendo DS emulator.", homepage: null, systems: ["nds"], games: [], art: "https://raw.githubusercontent.com/melonDS-emu/melonDS/HEAD/res/icon/melon_192x192.png", source: { repo: "melonDS-emu/melonDS" }, added: day(400), popularity: 6100 },
  { id: "ppsspp", name: "PPSSPP", kind: "emulator", method: null, requires: null, description: "PlayStation Portable emulator.", homepage: null, systems: ["psp"], games: [], art: "https://raw.githubusercontent.com/hrydgard/ppsspp/HEAD/icons/icon-512.svg", source: { repo: "hrydgard/ppsspp" }, added: day(400), popularity: 9900 },
  { id: "cemu", name: "Cemu", kind: "emulator", method: null, requires: null, description: "Wii U emulator.", homepage: null, systems: ["wiiu"], games: [], art: "https://raw.githubusercontent.com/cemu-project/Cemu/HEAD/src/resource/logo_icon.png", source: { repo: "cemu-project/Cemu" }, added: day(400), popularity: 7200 },
  { id: "snes9x", name: "Snes9x", kind: "emulator", method: null, requires: null, description: "Super Nintendo emulator.", homepage: null, systems: ["snes"], games: [], art: "https://raw.githubusercontent.com/snes9xgit/snes9x/HEAD/gtk/data/snes9x.svg", source: { repo: "snes9xgit/snes9x" }, added: day(400), popularity: 5200 },
  { id: "gopher64", name: "Gopher64", kind: "emulator", method: null, requires: null, description: "Fast, easy Nintendo 64 emulator.", homepage: null, systems: ["n64"], games: [], art: "https://raw.githubusercontent.com/gopher64/gopher64/HEAD/data/icon/gopher64.png", source: { repo: "gopher64/gopher64" }, added: day(6), popularity: 1400 },
  { id: "ares-emulator--ares", name: "ares", kind: "emulator", method: null, requires: null, description: "Multi-system emulator focused on accuracy.", homepage: null, systems: ["n64", "snes", "nes", "genesis", "gb", "gba"], games: [], art: "https://raw.githubusercontent.com/ares-emulator/ares/HEAD/ares/ares/resource/icon@2x.png", source: { repo: "ares-emulator/ares" }, added: day(400), popularity: 3300 },
];
const fullSupport = { install: true, launch: "direct" as const, configure: true, saves: true, notes: [] };
const sampleRatings: Record<string, { score: number; count: number }> = {
  zelda64recomp: { score: 4.8, count: 212 },
  shipwright: { score: 4.7, count: 388 },
  "ares-emulator--ares": { score: 3.6, count: 41 },
  duckstation: { score: 4.6, count: 150 },
  mgba: { score: 4.5, count: 96 },
};
// Like the real catalog, only entries with a build for this device: on a phone, the few with an
// Android release.
const ANDROID_BUILDS = new Set(["dusklight", "sonic3air", "mgba", "melonds", "ppsspp", "snes9x"]);
// UI tests (webdriver) emulate phones but keep the full sample list.
const onAndroid = typeof navigator !== "undefined" && !navigator.webdriver && /android/i.test(navigator.userAgent);
const androidUa = () => typeof navigator !== "undefined" && /android/i.test(navigator.userAgent);
let patchingOn = true;
/** Bytes the old app container left on a phone that had one. */
let oldContainer = androidUa() ? 640_000_000 : 0;
// What sources say about some samples: AI use, ended projects, players' reports.
const sampleFlags: Record<string, Partial<StoreItem>> = {
  heylisten: { ai: "generated", reports: { broken: 2, issues: 3 }, support: { install: true, launch: "direct", configure: true, saves: true, notes: [] } },
  banjorecomp: { ai: "assisted" },
  "perfect-dark": { ended: "The developer has stopped working on it. No more updates are planned.", support: { install: true, launch: "direct", configure: true, saves: true, notes: ["No longer updated: The developer has stopped working on it. No more updates are planned."] } },
};
// Every sample is listed by Quiver; ports by RecompLauncher too.
const storeItems: StoreItem[] = storeList.filter((i) => !onAndroid || ANDROID_BUILDS.has(i.id)).map((i) => {
  const sources = [
    { addon: "quiver", addon_name: "Quiver", source_id: i.id, support: fullSupport, page: `https://quiverlauncher.com/apps/${i.id}` },
    ...(i.kind === "port" ? [{ addon: "recomplauncher", addon_name: "RecompLauncher", source_id: i.id, support: fullSupport, page: `https://recomplauncher.com/game/${i.id}` }] : []),
  ];
  return { ...i, addon: "quiver", sources, support: fullSupport, rating: sampleRatings[i.id] ?? null, ...sampleFlags[i.id] };
});



let picks = 0;
// GitHub sign-in and favourites, kept in memory for the preview.
let githubLogin: string | null = null;
let signInPolls = 0;
const favourites = new Set<string>();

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
export function pickImageFile(): Promise<string | null> {
  return Promise.resolve("C:\\Users\\you\\Pictures\\cover.webp");
}

const base = "C:\\Users\\you\\AppData\\Roaming\\com.ensapra.romora";
const folders: Record<string, string | null> = { roms: null, saves: null, emulators: null, recomps: null, bios: null, shortcuts: null };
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

const choices = new Map<string, string>();
/** Settings › Library › "Allow deleting local files"; the mock library is RomM, so on. */
let allowDelete = true;
// Keep the preview's Home collection representative: these two downloaded games have an installed
// emulator selected, while the rest of the sample library still needs setup or a download.
choices.set("romm:2", "mgba");
choices.set("romm:6", "mgba");
let running: string | null = null;

// RetroAchievements in the preview: signed in, with made-up sets for a few games.
let raUser: string | null = "preview-player";
let raEmulators = true;
function badge(i: number, locked: boolean): string {
  const [a, b] = locked ? ["#3a3f4b", "#23262e"] : palette[i % palette.length];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="64" height="64" rx="10" fill="url(#g)"/><path d="M32 14l5 11 12 1-9 8 3 12-11-6-11 6 3-12-9-8 12-1z" fill="#fff" fill-opacity="${locked ? 0.25 : 0.85}"/></svg>`;
  return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
}
const raNames = [
  ["First Steps", "Finish the opening stage"],
  ["Collector", "Find 50 gems in one run"],
  ["No Hits", "Beat a boss without taking damage"],
  ["Speed Demon", "Finish world 2 in under 6 minutes"],
  ["Secret Path", "Find a hidden exit"],
  ["Completionist", "Open every chest"],
  ["Night Owl", "Play past midnight in game time"],
  ["Finale", "See the credits"],
];
function raProgress(g: Game) {
  const i = games.indexOf(g);
  const earnedCount = [3, 6, 0, 8, 2, 5][i % 6];
  const achievements = raNames.map(([title, description], n) => {
    const unlocked = n < earnedCount ? new Date(Date.now() - (earnedCount - n) * 86_400_000 * 3).toISOString() : null;
    return { id: 100 + n, title, description, points: [5, 10, 25, 10, 5, 50, 3, 25][n], badge: badge(n, !unlocked), unlocked, hardcore: !!unlocked && n % 2 === 0 };
  });
  achievements.sort((a, b) => (a.unlocked && b.unlocked ? b.unlocked.localeCompare(a.unlocked) : a.unlocked ? -1 : b.unlocked ? 1 : a.id - b.id));
  const earned = achievements.filter((a) => a.unlocked);
  return {
    game_id: 1000 + i,
    title: g.name,
    console: g.platform_name,
    icon: null,
    url: `https://retroachievements.org/game/${1000 + i}`,
    total: achievements.length,
    earned: earned.length,
    earned_hardcore: earned.filter((a) => a.hardcore).length,
    points: achievements.reduce((n, a) => n + a.points, 0),
    points_earned: earned.reduce((n, a) => n + a.points, 0),
    award: earned.length === achievements.length ? "mastered" : null,
    achievements,
  };
}

// Short descriptions in our own words, with the real genres and release years.
const summaries = [
  "Samus lands on Zebes again to recover the last Metroid. A dark, quiet world opens up one upgrade at a time, rewarding curiosity and sequence breaks.",
  "Catch, train and trade across Hoenn, then take on the Battle Frontier. The most complete version of the third generation.",
  "Eight racers, items flying everywhere and some of the best battle arenas ever made. Four players on one screen.",
  "A marsupial with a spin attack takes on Dr. Neo Cortex across jungles, ruins and factories, one crate at a time.",
  "A group of friends travels through time to stop a disaster far in the future. Fast battles, many endings and a soundtrack people still hum.",
  "Link shrinks to the size of a Picori to explore Hyrule from underneath, with a talking hat for company.",
  "Three days until the moon falls on Termina. Live them again and again, helping the town one mask at a time.",
  "A small purple dragon glides and charges across six homeworlds to free his frozen elders.",
  "Sonic and Tails race through Emerald Hill and beyond to stop Robotnik's Death Egg. Faster than the first, with spin dash and two players.",
  "Falling blocks, one more line. The handheld classic that sold the Game Boy.",
  "Alucard wakes to find Dracula's castle back. Explore, level up and find the secret that turns the whole map upside down.",
  "A bear and a bird with a backpack climb, fly and collect their way through Gruntilda's lair to rescue Tooty.",
];
const details: [string[], number][] = [
  [["Action", "Adventure"], 1994], [["RPG"], 2004], [["Racing"], 1996], [["Platformer"], 1996],
  [["RPG"], 1995], [["Action", "Adventure"], 2004], [["Action", "Adventure"], 2000], [["Platformer"], 1998],
  [["Platformer"], 1992], [["Puzzle"], 1989], [["Action", "RPG"], 1997], [["Platformer", "Adventure"], 1998],
];

export async function call<T>(cmd: string, args: any = {}): Promise<T> {
  await sleep(cmd === "list_games" ? 500 : 250);
  switch (cmd) {
    case "platform_info": {
      const ua = typeof navigator === "undefined" ? "" : navigator.userAgent;
      const os = /android/i.test(ua) ? "android" : /iphone|ipad|ipod/i.test(ua) ? "ios" : /windows/i.test(ua) ? "windows" : /mac/i.test(ua) ? "macos" : /linux/i.test(ua) ? "linux" : "unknown";
      return { os, arch: "wasm32", catalog_id: "preview", capabilities: { window_controls: false, app_updates: "unavailable", storage_folder_selection: false, library_folder_selection: true, managed_app_installation: false, session_completion: "unavailable" } } as T;
    }
    case "setup_state":
      return setup() as T;
    case "list_source_types":
      return sourceTypes.filter((s) => s.id !== "romm") as T;
    case "list_sources": {
      const stored = persistedSources();
      saveSources(stored);
      return stored as T;
    }
    case "add_source": {
      const values = args.values ?? {};
      if (args.typeId === "folder") return await call("add_folder_source", { path: values.path, name: values.name }) as T;
      if (args.typeId === "romm") return await call("add_romm_source", { ...values }) as T;
      throw `Preview does not support source type ${args.typeId}`;
    }
    case "add_folder_source": {
      const sources = persistedSources();
      const path = String(args.path);
      const name = String(args.name ?? "").trim() || path.split(/[\\/]/).filter(Boolean).at(-1) || "Games folder";
      const source = { id: `folder-${Date.now()}`, name, kind: "folder", connected: true, error: null, path, url: null } as SourceInfo;
      const next = [...sources, source];
      saveSources(next);
      if (!sources.length) store({ source: "local", path });
      return source as T;
    }
    case "add_romm_source": {
      if (currentRommAccount()) throw "Romora uses one RomM connection. Change it in Settings › RomM.";
      if (!String(args.password ?? "")) throw "Wrong username or password";
      const sources = persistedSources();
      const url = String(args.url).trim().replace(/\/$/, "");
      const host = url.replace(/^https?:\/\//, "");
      const name = String(args.name ?? "").trim() || host;
      const source = { id: `romm-${Date.now()}`, name, kind: "romm", connected: true, error: null, path: null, url: url.startsWith("http") ? url : `https://${url}` } as SourceInfo;
      if (!sources.length) {
        saveSources([{ ...source, id: "legacy" }]);
        store({ source: "romm", url: source.url, username: args.username });
      } else {
        store({ ...savedSetup(), savesAccount: { url: source.url, username: args.username } });
      }
      return source as T;
    }
    case "remove_source": {
      const next = persistedSources().filter((s) => s.id !== args.id);
      saveSources(next);
      if (!next.length) store(null);
      return undefined as T;
    }
    // The preview runs in a browser, never on Android: the system pickers return nothing.
    case "android_pick_tree":
    case "android_pick_image":
      return null as T;
    case "android_pick_files":
      return [] as T;
    case "download_apk_update":
    case "install_apk_update":
    case "check_app_update":
    case "check_apk_update":
      throw new Error("App updates are unavailable in the preview.");
    case "artwork_options": {
      const chosen = artworkChoices.get(String(args.id)) ?? "local";
      const opts: ArtworkOption[] = [
        { source: "local", label: "Beside the game file", path: null, selected: false },
        { source: "romm", label: "RomM artwork", path: null, selected: false },
        { source: "online", label: "Found online", path: null, selected: false },
      ];
      if (customArtwork.has(String(args.id))) opts.unshift({ source: "custom", label: "Custom image", path: customArtwork.get(String(args.id))!, selected: false });
      return opts.map((o) => ({ ...o, selected: o.source === chosen })) as T;
    }
    case "choose_artwork":
      artworkChoices.set(String(args.id), String(args.source));
      return undefined as T;
    case "set_custom_artwork":
      customArtwork.set(String(args.id), String(args.sourcePath));
      artworkChoices.set(String(args.id), "custom");
      return undefined as T;
    case "clear_custom_artwork":
      customArtwork.delete(String(args.id));
      if (artworkChoices.get(String(args.id)) === "custom") artworkChoices.set(String(args.id), "local");
      return undefined as T;
    case "refresh_artwork":
      return undefined as T;
    case "clear_artwork_cache":
      covers.clear();
      return 4_200_000 as T;
    case "romm_probe": {
      const url = String(args.url).trim();
      if (!url.includes(".") && !url.includes("localhost")) throw "Could not reach that address";
      const full = /^https?:\/\//i.test(url) ? url : `https://${url}`;
      return { url: full, version: "5.4.1", insecure: full.toLowerCase().startsWith("http://") } as T;
    }
    case "romm_login":
      if (!args.password) throw "Wrong username or password";
      store({ source: "romm", url: args.url, username: args.username });
      return undefined as T;
    case "set_local_folder":
      store({ source: "local", path: args.path });
      return { platforms: 5, games: 12 } as T;
    case "reset_setup":
      store({}); // not null, so `?demo` doesn't sign straight back in
      return undefined as T;
    case "list_games":
      if (!announcedSaves) {
        announcedSaves = true;
        setTimeout(() => emit("saves-synced", { uploaded: [], downloaded: [], conflicts: [], errors: [], not_downloaded: [...savesNotHere].map((game_id) => ({ game_id })) }), 400);
      }
      const localDownloads = !!savedSetup()?.disconnectedLibrary;
      return games.filter((g) => !localDownloads || g.downloaded).map((g) => ({ ...g })) as T;
    case "game_cover": {
      const i = games.findIndex((g) => g.id === args.id);
      return (await cover(i)) as T;
    }
    case "romm_sign_in_again":
      await sleep(400);
      return undefined as T;
    case "native_setup_available":
      // No port in the preview ships a recomplauncher setup profile.
      return false as T;
    case "native_setup":
      throw "Port setup is not available in the preview";
    case "setup_game": {
      await sleep(1400);
      // The preview has no PlayStation BIOS, so setting up a PlayStation game stops there.
      const g = games.find((x) => x.id === args.id)!;
      if (g.platform !== "psx") return null as T;
      return {
        emulator: "DuckStation",
        system: "psx",
        missing: [{ name: "PlayStation BIOS", files: ["scph5501.bin", "scph1001.bin", "scph7001.bin"], hint: "Any one of these, for US games" }],
        folder: `${base}\\bios\\psx`,
        sign_in: false,
        message: "DuckStation needs a PlayStation BIOS to play this game. It isn't in your BIOS folder or on your RomM server.",
      } as T;
    }
    case "cached_game_details":
      return null as T;
    case "game_picture":
    case "app_pictures":
      // The preview's pictures come from the covers Addons (in-game shots, title screens).
      return (args.path ? null : []) as T;
    case "game_details": {
      const i = games.findIndex((g) => g.id === args.id);
      if (games[i]?.save_only)
        return { summary: "The third generation remake of the first Pokémon games, for the Game Boy Advance.", rating: 8.8, genres: ["RPG"], release_year: 2004, last_played: null, minutes_played: 1980, latest_save: new Date(Date.now() - 60 * 86_400_000).toISOString(), latest_save_name: "Pokemon FireRed.sav", screenshots: [] } as T;
      const played = [520, 754, 95, 0, 1312, 48, 610, 2210, 12, 35, 380, 64][i];
      const day = 86_400_000;
      return {
        summary: summaries[i],
        rating: [9.4, 8.9, 8.5, 8.1, 9.5, 8.7, 9.2, 8.3, 8.6, 8.8, 9.3, 9.0][i],
        genres: details[i][0],
        release_year: details[i][1],
        last_played: games[i].last_played ? new Date(games[i].last_played! * 1000).toISOString() : null,
        minutes_played: played,
        latest_save: played ? new Date(Date.now() - (i + 1) * 2 * day).toISOString() : null,
        latest_save_name: played ? `${games[i].name}.${games[i].platform === "gba" ? "sav" : "srm"}` : null,
        screenshots: [],
      } as T;
    }
    case "list_saves": {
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
      return (args.id ? list.filter((s) => s.game_id === args.id) : list) as T;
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
    case "system_insets":
      return { top: 0, right: 0, bottom: 0, left: 0 } as T;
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
    case "romm_account":
      return currentRommAccount() as T;
    case "romm_disconnect": {
      const current = setup();
      const stored = savedSetup();
      if (current.source === "romm") {
        const [primary, ...otherSources] = persistedSources();
        const path = current.download_dir;
        if (primary) saveSources([{ ...primary, name: "Downloaded games", kind: "folder", path, url: null }, ...otherSources]);
        store({ source: "local", path, disconnectedLibrary: true, saveTarget: "folder" });
      } else {
        store({ ...stored, savesAccount: null, saveTarget: "folder" });
      }
      return undefined as T;
    }
    case "romm_connect":
    case "romm_check": {
      await sleep(700);
      if (cmd === "romm_connect") {
        if (!/^https?:\/\//.test(String(args.url))) throw "Type the server address, starting with https://";
        const current = setup();
        const stored = savedSetup();
        const account = { url: args.url, username: args.username };
        if (current.source === "romm" || stored?.disconnectedLibrary) {
          const [primary, ...otherSources] = persistedSources();
          if (primary) saveSources([{ ...primary, name: account.url, kind: "romm", path: null, url: account.url }, ...otherSources]);
          store({ source: "romm", ...account, saveTarget: current.save_target });
        } else {
          store({ ...stored, savesAccount: account });
        }
      }
      const rommAccount = currentRommAccount();
      if (!rommAccount) return { ok: false, message: "RomM is not set up" } as T;
      return { ok: true, message: `Connected to ${rommAccount.url.replace(/^https?:\/\//, "")} · RomM 4.4, signed in as ${rommAccount.username}` } as T;
    }
    case "download_settings":
      return { ...downloadSettings } as T;
    case "set_download_settings":
      downloadSettings = { ...args.settings };
      return { ...downloadSettings } as T;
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
    case "prereleases":
      return prereleases as T;
    case "set_prereleases":
      prereleases = args.on;
      return undefined as T;
    case "app_patching":
      return { available: androidUa(), on: patchingOn } as T;
    case "set_app_patching":
      patchingOn = args.on;
      return undefined as T;
    case "needs_reinstall":
      // The samples were there before Romora ("latest"); what it installs has a version.
      return (androidUa() && patchingOn && installedApps.get(args.id)?.version === "latest") as T;
    case "uninstall_for_reinstall": {
      // As in Android's own screen, the player says yes or keeps the app.
      const gone = window.confirm(`Do you want to uninstall ${args.id}?`);
      if (gone) installedApps.delete(args.id);
      return gone as T;
    }
    case "old_container":
      return { size: oldContainer, not_copied: 0 } as T;
    case "clear_old_container":
      oldContainer = 0;
      return undefined as T;
    case "app_support":
      return (storeItems.find((i) => i.id === args.id)?.support ?? null) as T;
    case "app_versions":
      return versionsFor(args.id).map((v) => ({ ...v })) as T;
    case "install_app_version": {
      const item = storeItems.find((i) => i.id === args.id)!;
      askedVersion.set(args.id, args.version);
      queue.add(
        { id: `app:${args.id}`, title: item.name, subtitle: args.version, kind: item.kind === "emulator" ? "emulator" : "recomp", steps: ["download", "verify", "extract", "install"], total: 48_000_000 },
        60_000_000,
      );
      return undefined as T;
    }
    case "use_app_version": {
      const list = versionsFor(args.id);
      if (!list.some((v) => v.version === args.version && v.installed)) throw `Version ${args.version} is not on this device`;
      for (const v of list) v.current = v.version === args.version;
      installedApps.set(args.id, { id: args.id, version: args.version, file: "", path: "" });
      return undefined as T;
    }
    case "remove_app_version": {
      const v = versionsFor(args.id).find((x) => x.version === args.version);
      if (v?.current) throw "That version is in use; pick another one first, or uninstall";
      if (v) v.installed = false;
      return undefined as T;
    }
    case "app_updates":
      return [...installedApps.values()]
        .filter((a) => a.version !== "v1.2.2" && a.version !== "latest" && !a.linked && storeItems.some((i) => i.id === a.id))
        .map((a) => ({ id: a.id, current: a.version, latest: "v1.2.2", channel: "stable", declined: false })) as T;
    case "window_mode":
      return windowMode as T;
    case "set_window_mode":
      windowMode = args.mode;
      return undefined as T;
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
    case "romm_game_id":
      return (String(args.id).startsWith("romm:") ? args.id : null) as T;
    case "refresh_saves":
    case "sync_game_saves": {
      await sleep(900);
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
    case "check_saves": {
      await sleep(300);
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
    case "game_save_dir":
      return `/home/player/.local/share/romora/saves/${args.id}` as T;
    case "storage_usage": {
      const roms = games.filter((g) => g.downloaded).reduce((n, g) => n + g.size, 0);
      return { roms, apps: installedApps.size * 61_000_000, saves: 2_300_000, covers: 3_400_000, free: 212_000_000_000, total: 512_000_000_000 } as T;
    }
    case "romm_login_saves":
      if (!args.password) throw "Wrong username or password";
      store({ ...savedSetup(), savesAccount: { url: args.url, username: args.username }, saveTarget: "romm" });
      return undefined as T;
    case "set_save_target":
      store({ ...savedSetup(), source: setup().source, url: setup().romm_url, username: setup().username, saveTarget: args.target });
      return undefined as T;
    case "storage_folders":
      return folderList() as T;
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
    case "store_items":
      // Preview: a catalog that takes a while (set in localStorage).
      if (localStorage.getItem("romora-preview-slow-store") === "1") await sleep(2_000);
      return storeItems as T;
    case "console_names":
      return { "philips-cd-i": "Philips CD-i", mobile: "Legacy Mobile Device", win: "Windows", ps5: "PlayStation 5", arcade: "Arcade" } as T;
    case "resolve_download": {
      if (args.id === "oot-reloaded") throw "No file of release linux-v0.1.0-beta is for this device";
      return {
        version: "v1.2.2",
        file: `${args.id}-windows.zip`,
        url: "",
        size: 48_000_000,
        digest: null,
      } as T;
    }
    case "installed_apps":
      return [...installedApps.values()] as T;
    case "downloaded_app_icons":
      return {} as T;
    case "install_app": {
      const item = storeItems.find((i) => i.id === args.id)!;
      queue.add(
        { id: `app:${item.id}`, title: item.name, subtitle: "v1.2.2", kind: item.kind === "emulator" ? "emulator" : "recomp", steps: ["download", "verify", "extract", "install"], total: 48_000_000 },
        9_000_000,
      );
      return null as T;
    }
    case "android_permissions":
      return { install_apps: true, all_files: true, usage_access: true } as T;
    case "open_android_permission":
      return undefined as T;
    case "link_app":
      await sleep(400);
      installedApps.set(args.id, { id: args.id, version: "", file: "", path: args.folder, linked: true });
      return undefined as T;
    case "uninstall_app":
      await sleep(900);
      installedApps.delete(args.id);
      return undefined as T;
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
      if (app && !shared) installedApps.delete(app);
      return { rom, app: app && !shared ? app : null } as T;
    }
    case "allow_delete_local":
      return allowDelete as T;
    case "set_allow_delete_local":
      allowDelete = args.allowed;
      return allowDelete as T;
    case "prepare_game": {
      if (args.option) choices.set(args.id, args.option);
      const g = games.find((x) => x.id === args.id)!;
      if (!g.downloaded) void call("download_game", { id: args.id });
      if (args.option && !installedApps.has(args.option)) void call("install_app", { id: args.option });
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
    case "port_art": {
      // The game's cover when it's in the library, as the app does.
      const norm = (t: string) => t.toLowerCase().replace(/[^a-z0-9]/g, "");
      const mine = games.findIndex((g) => g.platform === args.platform && norm(g.name) === norm(args.title));
      if (mine >= 0) return { path: await cover(mine), kind: "cover" } as T;
      // Otherwise a stand-in for the port's own icon, so the preview shows how one sits on a tile.
      const i = storeItems.findIndex((s) => s.games.some((g) => g.title === args.title));
      if (i < 0 || i % 2) return null as T;
      const [a, b] = palette[i % palette.length];
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128"><rect width="128" height="128" rx="28" fill="${b}"/><circle cx="64" cy="64" r="34" fill="${a}"/><text x="64" y="78" text-anchor="middle" font-family="Segoe UI,Arial" font-size="40" font-weight="800" fill="#fff">${args.title[0]}</text></svg>`;
      return { path: "data:image/svg+xml;utf8," + encodeURIComponent(svg), kind: "logo" } as T;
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
    case "native_setup_available":
      return false as T;
    case "running_game":
      return running as T;
    case "open_bios_folder":
    case "open_game_folder":
      return undefined as T;
    case "play_game": {
      const g = games.find((x) => x.id === args.id)!;
      const opts = playOptions(g.platform, g.name);
      const using = opts.find((o: any) => o.id === choices.get(g.id)) ?? opts[0];
      if (!using) throw `Nothing in the catalog plays ${g.platform} games on this device yet`;
      // Like the app: playing remembers the way it was played.
      choices.set(g.id, using.id);
      const status = (stage: string, extra: object = {}) =>
        emit("game-status", { id: g.id, stage, with: using.name, message: null, minutes: null, ...extra });
      // The preview has no PlayStation BIOS, so those games show the setup prompt.
      if (using.id === "duckstation") {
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
    case "save_compat": {
      // Preview: every game has a battery save; the first emulator reads it, the others can
      // convert it, ports don't.
      const ids: string[] = args.options ?? [];
      const kind = (id: string) => storeItems.find((i) => i.id === id)?.kind;
      const firstEmu = ids.find((id) => kind(id) === "emulator");
      const options = Object.fromEntries(ids.map((id) => [id, id === firstEmu ? "works" : kind(id) === "port" ? "new" : "converts"]));
      return { file: "Game.sav", options } as T;
    }
    case "github_account":
      return { sign_in_available: true, login: githubLogin } as T;
    case "github_sign_in_start":
      signInPolls = 0;
      return { device_code: "mock", user_code: "R0M0-RA42", verification_uri: "https://github.com/login/device", interval: 2, expires_in: 900 } as T;
    case "github_sign_in_poll":
      if (++signInPolls < 3) return { status: "pending", interval: null } as T;
      githubLogin = "preview-player";
      return { status: "done", login: githubLogin } as T;
    case "github_sign_out":
      githubLogin = null;
      return undefined as T;
    case "settings_sync_pull":
      return null as T;
    case "settings_sync_push":
      return undefined as T;
    case "config_sync_read":
      return {} as T;
    case "config_sync_write":
      return [] as T;
    case "set_favourite":
      if (args.favourite) favourites.add(args.id);
      else favourites.delete(args.id);
      return undefined as T;
    case "favourite_choices":
      return Object.fromEntries([...favourites].map((id) => [id, { on: true, at: 0 }])) as T;
    case "merge_favourite_choices":
      return Object.fromEntries([...favourites].map((id) => [id, { on: true, at: 0 }])) as T;
    case "ra_account":
      return { user: raUser, emulators: raEmulators } as T;
    case "ra_sign_in":
      if (!args.user?.trim() || !args.apiKey?.trim()) throw "Enter your user name and web API key";
      if (args.apiKey.trim().length < 8) throw "RetroAchievements did not accept the web API key";
      raUser = args.user.trim();
      raEmulators = !!args.password;
      return { user: raUser, emulators: raEmulators } as T;
    case "ra_sign_out":
      raUser = null;
      raEmulators = false;
      return undefined as T;
    case "ra_game_progress": {
      if (!raUser) return { status: "signed_out" } as T;
      const g = games.find((x) => x.id === args.id)!;
      if (g.platform === "n64" && g.name.startsWith("Cloud")) return { status: "not_found" } as T;
      return { status: "found", matched_by: g.downloaded ? "hash" : "title", progress: raProgress(g) } as T;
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
      throw `Preview has no mock for ${cmd}`;
  }
}
