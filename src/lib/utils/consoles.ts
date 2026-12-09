import { ROMM_ICONS, rommIcons } from "./rommIcons";

// Console display names and the other names people search them by, keyed by RomM platform slug.

/** Display names, in shelf order: Nintendo, Sony, Microsoft, Sega, others. */
export const consoleNames: Record<string, string> = {
  nes: "NES", snes: "SNES", n64: "Nintendo 64", gb: "Game Boy", gbc: "Game Boy Color", gba: "Game Boy Advance",
  nds: "Nintendo DS", "3ds": "Nintendo 3DS", ngc: "GameCube", wii: "Wii", wiiu: "Wii U", switch: "Switch", "switch-2": "Switch 2",
  psx: "PlayStation", ps2: "PlayStation 2", ps3: "PlayStation 3", ps4: "PlayStation 4", ps5: "PlayStation 5", psp: "PSP", psvita: "PS Vita",
  xbox: "Xbox", xbox360: "Xbox 360", xboxone: "Xbox One", "series-x-s": "Xbox Series X|S",
  sms: "Master System", genesis: "Genesis / Mega Drive", segacd: "Sega CD", sega32: "32X", saturn: "Saturn", dc: "Dreamcast", gamegear: "Game Gear",
  pce: "PC Engine", tg16: "PC Engine", ngp: "Neo Geo Pocket", neogeoaes: "Neo Geo", ws: "WonderSwan",
  "3do": "3DO", "philips-cd-i": "Philips CD-i", arcade: "Arcade",
};

/** Not consoles: games for computers and phones. They get folders too, after every console. */
const notConsoles: Record<string, string> = {
  win: "PC", dos: "DOS", linux: "Linux", mac: "Mac", browser: "Browser", mobile: "Mobile", android: "Android", ios: "iOS", other: "Other",
};

/** Every other console's name, from the RomM list the app carries (see `registerConsoleNames`). */
let known: Record<string, string> = {};
export function registerConsoleNames(names: Record<string, string>) {
  known = names;
}

/** Other names and abbreviations, so "ps1", "famicom" or "mega drive" find the right console. */
export const consoleAliases: Record<string, string[]> = {
  nes: ["famicom", "nintendo entertainment system", "fc"],
  snes: ["super nintendo", "super famicom", "sfc"],
  n64: ["nintendo 64", "ultra 64"],
  gb: ["gameboy"],
  gbc: ["gameboy color", "game boy colour"],
  gba: ["gameboy advance"],
  nds: ["ds"],
  "3ds": ["3ds"],
  ngc: ["gamecube", "nintendo gamecube", "gc"],
  switch: ["nintendo switch", "nx"],
  "switch-2": ["nintendo switch 2"],
  psx: ["ps1", "psone", "playstation 1"],
  ps2: ["playstation 2"],
  ps3: ["playstation 3"],
  ps4: ["playstation 4"],
  psp: ["playstation portable"],
  psvita: ["vita", "playstation vita"],
  xbox360: ["x360", "360"],
  sms: ["sega master system", "mark iii"],
  genesis: ["mega drive", "megadrive", "md", "sega genesis"],
  dc: ["sega dreamcast"],
  pce: ["turbografx", "turbografx 16", "tg16"],
  ngp: ["neo geo pocket color", "ngpc"],
  ws: ["wonderswan color", "wsc"],
};

const order = Object.keys(consoleNames);
const lastOrder = Object.keys(notConsoles);

/** A slug with no name anywhere still reads as words, short ones as letters: "casio-pv-2000" -> "Casio PV 2000"
 * (the same rule scripts/sync-platforms.mjs uses). */
const titleCase = (slug: string) =>
  slug.split(/[-_\s]+/).filter(Boolean).map((w) => (w.length <= 3 && /[a-z]/.test(w) ? w.toUpperCase() : w[0].toUpperCase() + w.slice(1))).join(" ");

/**
 * The one name a console shows everywhere (Library, Store, game info, search): Romora's curated
 * name first, then the name the game's source gave (`fallback`, e.g. RomM's), then RomM's list.
 */
export const consoleName = (slug: string, fallback?: string) =>
  consoleNames[slug] ?? notConsoles[slug] ?? (fallback?.trim() || known[slug]) ?? titleCase(slug);

/** Whether it is a console, rather than games for a computer or a phone. */
export const isConsole = (slug: string) => !(slug in notConsoles);

/** Position on the shelf, for sorting: known consoles, then other consoles, then computers and phones. */
export const consoleRank = (slug: string) =>
  order.includes(slug) ? order.indexOf(slug) : slug in notConsoles ? order.length + 1 + lastOrder.indexOf(slug) : order.length;

/** Every name a console goes by: slug, display name and aliases. */
export const consoleTerms = (slug: string, displayName?: string) => [
  slug,
  displayName ?? consoleName(slug),
  ...(consoleAliases[slug] ?? []),
];

// Console pictures: the icons RomM's own web app shows, looked up by slug in the list
// scripts/sync-platforms.mjs generates. Linked from GitHub at a pinned commit, never shipped.
export const ICON_CREDIT = {
  name: "RomM platform icons",
  license: "AGPL-3.0, some CC BY 4.0 (libretro)",
  url: "https://github.com/rommapp/romm/tree/master/frontend/assets/platforms",
};

/** The console's picture, or null when RomM has none for it (Romora's drawn art shows instead). */
export function consoleIcon(slug: string): string | null {
  const file = rommIcons[slug];
  return file ? ROMM_ICONS + file : null;
}

/** Whether RomM knows the console well enough to show it: computers and phones always count. */
export const inRomm = (slug: string) => slug in rommIcons || !isConsole(slug);
