// The sample catalog of ports and emulators, and which of them are installed.
import type { Installed, StoreItem } from "../api";
import { day } from "./core";
import { romoraOnly, showcase, showcaseChoices, showcaseStore } from "./showcase";

/** Preview (when `romora-preview-old-apps` is set in localStorage): the emulators have an update. */
const appVersion = typeof localStorage !== "undefined" && localStorage.getItem("romora-preview-old-apps") === "1" ? "v1.2.1" : "latest";
export const installedApps = new Map<string, Installed>(showcase ? showcaseChoices.map(([, id]) => [id, { id, version: "latest", file: "", path: "" }]) : [
  ["duckstation", { id: "duckstation", version: appVersion, file: "", path: "" }],
  ["mgba", { id: "mgba", version: appVersion, file: "", path: "" }],
  // Installed before Addons, under the id the old catalog used: the Library still shows and removes it.
  ["ares", { id: "ares", version: "v148", file: "", path: "" }],
]);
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
// What sources say about some samples: AI use, ended projects, players' reports.
const sampleFlags: Record<string, Partial<StoreItem>> = {
  heylisten: { ai: "generated", reports: { broken: 2, issues: 3 }, support: { install: true, launch: "direct", configure: true, saves: true, notes: [] } },
  banjorecomp: { ai: "assisted" },
  "perfect-dark": { ended: "The developer has stopped working on it. No more updates are planned.", support: { install: true, launch: "direct", configure: true, saves: true, notes: ["No longer updated: The developer has stopped working on it. No more updates are planned."] } },
};
// Every sample is listed by Quiver; ports by RecompLauncher too.
export const storeItems: StoreItem[] = (showcase ? showcaseStore : storeList.filter((i) => !onAndroid || ANDROID_BUILDS.has(i.id))).map((i) => {
  const sources = romoraOnly.has(i.id) ? [{ addon: "romora", addon_name: "Romora", source_id: i.id, support: fullSupport }] : [
    { addon: "quiver", addon_name: "Quiver", source_id: i.id, support: fullSupport, page: `https://quiverlauncher.com/apps/${i.id}` },
    ...(i.kind === "port" ? [{ addon: "recomplauncher", addon_name: "RecompLauncher", source_id: i.id, support: fullSupport, page: `https://recomplauncher.com/game/${i.id}` }] : []),
  ];
  return { ...i, addon: sources[0].addon, sources, support: fullSupport, ...(!showcase && { rating: sampleRatings[i.id] ?? null, ...sampleFlags[i.id] }) };
});
