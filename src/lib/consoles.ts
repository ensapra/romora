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

/** "philips-cd-i" with no name anywhere still reads as words: "Philips Cd I". */
const titleCase = (slug: string) => slug.split(/[-_\s]+/).filter(Boolean).map((w) => w[0].toUpperCase() + w.slice(1)).join(" ");

export const consoleName = (slug: string) => consoleNames[slug] ?? notConsoles[slug] ?? known[slug] ?? titleCase(slug);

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

// Console pictures: libretro's "Systematic" icons from retroarch-assets (CC BY 4.0), loaded from
// GitHub at a pinned commit. Romora links to them and does not ship or host them.
const ICONS = "https://raw.githubusercontent.com/libretro/retroarch-assets/8c918e2872482139273374ef4cc6c7aff34d7585/xmb/systematic/png/";
export const ICON_CREDIT = { name: "libretro retroarch-assets", license: "CC BY 4.0", url: "https://github.com/libretro/retroarch-assets" };

/** libretro system names, keyed by RomM platform slug (with the common alternative slugs). */
const iconNames: Record<string, string> = {
  nes: "Nintendo - Nintendo Entertainment System",
  famicom: "Nintendo - Nintendo Entertainment System",
  fds: "Nintendo - Family Computer Disk System",
  snes: "Nintendo - Super Nintendo Entertainment System",
  sfam: "Nintendo - Super Nintendo Entertainment System",
  n64: "Nintendo - Nintendo 64",
  gb: "Nintendo - Game Boy",
  gbc: "Nintendo - Game Boy Color",
  gba: "Nintendo - Game Boy Advance",
  nds: "Nintendo - Nintendo DS",
  "3ds": "Nintendo - Nintendo 3DS",
  ngc: "Nintendo - GameCube",
  gamecube: "Nintendo - GameCube",
  gc: "Nintendo - GameCube",
  wii: "Nintendo - Wii",
  wiiu: "Nintendo - Wii U",
  switch: "Nintendo - Switch",
  "virtual-boy": "Nintendo - Virtual Boy",
  vb: "Nintendo - Virtual Boy",
  "pokemon-mini": "Nintendo - Pokemon Mini",
  psx: "Sony - PlayStation",
  ps: "Sony - PlayStation",
  ps2: "Sony - PlayStation 2",
  ps3: "Sony - Playstation 3",
  ps4: "Sony - PlayStation 4",
  psp: "Sony - PlayStation Portable",
  psvita: "Sony - PlayStation Vita",
  xbox: "Microsoft - Xbox",
  xbox360: "Microsoft - Xbox 360",
  sms: "Sega - Master System - Mark III",
  genesis: "Sega - Mega Drive - Genesis",
  "genesis-slash-megadrive": "Sega - Mega Drive - Genesis",
  megadrive: "Sega - Mega Drive - Genesis",
  md: "Sega - Mega Drive - Genesis",
  segacd: "Sega - Mega-CD - Sega CD",
  sega32: "Sega - 32X",
  "sega32x": "Sega - 32X",
  gamegear: "Sega - Game Gear",
  gg: "Sega - Game Gear",
  saturn: "Sega - Saturn",
  dc: "Sega - Dreamcast",
  dreamcast: "Sega - Dreamcast",
  sg1000: "Sega - SG-1000",
  pce: "NEC - PC Engine - TurboGrafx 16",
  tg16: "NEC - PC Engine - TurboGrafx 16",
  pcecd: "NEC - PC Engine CD - TurboGrafx-CD",
  pcfx: "NEC - PC-FX",
  neogeo: "SNK - Neo Geo",
  ngp: "SNK - Neo Geo Pocket",
  ngpc: "SNK - Neo Geo Pocket Color",
  ws: "Bandai - WonderSwan",
  wsc: "Bandai - WonderSwan Color",
  atari2600: "Atari - 2600",
  atari5200: "Atari - 5200",
  atari7800: "Atari - 7800",
  lynx: "Atari - Lynx",
  jaguar: "Atari - Jaguar",
  colecovision: "Coleco - ColecoVision",
  intellivision: "Mattel - Intellivision",
  vectrex: "GCE - Vectrex",
  "3do": "The 3DO Company - 3DO",
  msx: "Microsoft - MSX",
  // Other consoles and computers RomM libraries often hold, plus IGDB's alternative slugs.
  "new-nintendo-3ds": "Nintendo - New Nintendo 3DS",
  "nintendo-dsi": "Nintendo - Nintendo DSi",
  "64dd": "Nintendo - Nintendo 64DD",
  "family-computer-disk-system": "Nintendo - Family Computer Disk System",
  satellaview: "Nintendo - Satellaview",
  "sufami-turbo": "Nintendo - Sufami Turbo",
  "g-and-w": "Nintendo - Game & Watch",
  virtualboy: "Nintendo - Virtual Boy",
  "switch-2": "Nintendo - Switch 2",
  ps5: "Sony - PlayStation 5",
  xboxone: "Microsoft - Xbox One",
  msx2: "Microsoft - MSX2",
  naomi: "Sega - Naomi",
  "turbografx16--1": "NEC - PC Engine - TurboGrafx 16",
  "pc-9800-series": "NEC - PC-98",
  neogeoaes: "SNK - Neo Geo",
  neogeomvs: "SNK - Neo Geo",
  "neo-geo-cd": "SNK - Neo Geo CD",
  "neo-geo-pocket": "SNK - Neo Geo Pocket",
  "neo-geo-pocket-color": "SNK - Neo Geo Pocket Color",
  wonderswan: "Bandai - WonderSwan",
  "wonderswan-color": "Bandai - WonderSwan Color",
  "atari-st": "Atari - ST",
  arcade: "MAME",
  "philips-cd-i": "Philips - CD-i",
  mobile: "Mobile - J2ME",
  "series-x-s": "Microsoft - Xbox Series X",
  dos: "DOS",
  c64: "Commodore - 64",
  amiga: "Commodore - Amiga",
  acpc: "Amstrad - CPC",
  zxs: "Sinclair - ZX Spectrum",
  "sharp-x68000": "Sharp - X68000",
};

/** libretro's name for a console ("Nintendo - Nintendo 64"), as its thumbnail folders use. */
export const libretroSystem = (slug: string): string | null => iconNames[slug] ?? null;

/** The console's picture, or null when libretro has none for it (Romora's drawn art shows instead). */
export function consoleIcon(slug: string): string | null {
  const name = iconNames[slug];
  return name ? ICONS + encodeURIComponent(`${name}.png`) : null;
}
