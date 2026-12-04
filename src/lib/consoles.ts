// Console display names and the other names people search them by, keyed by RomM platform slug.

/** Display names, in shelf order: Nintendo, Sony, Microsoft, Sega, others. */
export const consoleNames: Record<string, string> = {
  nes: "NES", snes: "SNES", n64: "Nintendo 64", gb: "Game Boy", gbc: "Game Boy Color", gba: "Game Boy Advance",
  nds: "Nintendo DS", "3ds": "Nintendo 3DS", wiiu: "Wii U",
  psx: "PlayStation", ps2: "PlayStation 2", ps3: "PlayStation 3", ps4: "PlayStation 4", psp: "PSP", psvita: "PS Vita",
  xbox: "Xbox", xbox360: "Xbox 360",
  sms: "Master System", genesis: "Genesis / Mega Drive", dc: "Dreamcast",
  pce: "PC Engine", ngp: "Neo Geo Pocket", ws: "WonderSwan",
};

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

export const consoleName = (slug: string) => consoleNames[slug] ?? slug;

/** Position on the shelf, for sorting; unknown consoles go last. */
export const consoleRank = (slug: string) => (order.includes(slug) ? order.indexOf(slug) : order.length);

/** Every name a console goes by: slug, display name and aliases. */
export const consoleTerms = (slug: string, displayName?: string) => [
  slug,
  displayName ?? consoleName(slug),
  ...(consoleAliases[slug] ?? []),
];
