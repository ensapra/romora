// The library behind `?showcase`: what the README screenshots and the showcase video are taken from
// (docs/showcase.md). `?demo` keeps its 12 games, which the UI tests count on.
//
// Real games with their real covers and landscape art, all linked, never shipped. Each is only
// offered through ports and emulators Romora's own Addons list for the device shown: check them
// against addons/ and the live catalogs before adding one.
import type { Game, StoreItem } from "../api";
import { DAY, day } from "./core";

/** `?showcase` in the address. */
export const showcase = typeof location !== "undefined" && new URLSearchParams(location.search).has("showcase");
const onAndroid = typeof navigator !== "undefined" && /android/i.test(navigator.userAgent);

const LIBRETRO = "https://raw.githubusercontent.com/libretro-thumbnails";
const MEDIA = "https://recompstore.com/media/pc-";
const libretro = (system: string, folder: string, file: string) => `${LIBRETRO}/${system}/master/${folder}/${encodeURIComponent(file)}.png`;

const WIIU = "Nintendo_-_Wii_U", GC = "Nintendo_-_GameCube", N64 = "Nintendo_-_Nintendo_64", SN = "Nintendo_-_Super_Nintendo_Entertainment_System";
const GBA = "Nintendo_-_Game_Boy_Advance", GB = "Nintendo_-_Game_Boy", PS = "Sony_-_PlayStation", PS2 = "Sony_-_PlayStation_2", MD = "Sega_-_Mega_Drive_-_Genesis";

interface Sample {
  name: string; platform: string; platform_name: string;
  /** Its libretro-thumbnails folder and file, for its box, title screen and in-game picture. */
  files?: [system: string, file: string];
  /** Its box, when libretro has none. */
  box?: string;
  hero: string;
  mb: number; genres: string[]; year: number; rating: number;
  /** Days since it was last played, and for how many minutes in all. */
  played: number | null; minutes: number;
  /** The way it is played on a computer and on Android, when it is set up there. */
  desktop?: string; android?: string;
  summary: string;
}

const samples: Sample[] = [
  { name: "The Legend of Zelda: The Wind Waker HD", platform: "wiiu", platform_name: "Wii U", files: [WIIU, "Legend of Zelda, The - The Wind Waker HD (USA, Asia) (En,Fr,Es)"], hero: `${MEDIA}zeldawwhdrecomp-hero4k-a95a4009.jpg`,
    mb: 2_580, genres: ["Action", "Adventure"], year: 2013, rating: 9.4, played: 2, minutes: 1_145, android: "zeldawwhdrecomp",
    summary: "Link leaves his island aboard a talking boat to find his sister. A wide open sea, an island in every square of the map and the wind at your command." },
  { name: "The Legend of Zelda: Twilight Princess", platform: "ngc", platform_name: "GameCube", files: [GC, "Legend of Zelda, The - Twilight Princess (USA)"], hero: `${MEDIA}dusklight-hero4k-0d972fb2.jpg`,
    mb: 1_390, genres: ["Action", "Adventure"], year: 2006, rating: 9.3, played: 1, minutes: 2_010, android: "dusklight",
    summary: "Twilight spreads over Hyrule, and inside it Link becomes a wolf. A long, moody adventure with some of the best dungeons in the series." },
  { name: "The Legend of Zelda: Breath of the Wild", platform: "wiiu", platform_name: "Wii U", files: [WIIU, "Legend of Zelda, The - Breath of the Wild (USA) (En,Fr,Es)"], hero: `${MEDIA}savagewindrecomp-hero-b1161c40.jpg`,
    mb: 13_120, genres: ["Action", "Adventure"], year: 2017, rating: 9.7, played: 0.2, minutes: 5_340, desktop: "cemu", android: "cemu",
    summary: "Link wakes after a hundred years to a wild, quiet Hyrule. Climb anything, glide anywhere and take on the castle whenever you dare." },
  { name: "The Legend of Zelda: Ocarina of Time", platform: "switch-2", platform_name: "Switch 2", box: "https://cdn.wikimg.net/en/zeldawiki/images/b/b5/OoTNS2_NA_Box_Art.png", hero: `${MEDIA}rekarina-hero_web-47c6c958.jpg`,
    mb: 18_400, genres: ["Action", "Adventure"], year: 2026, rating: 9.5, played: 3, minutes: 640, android: "banana-native",
    summary: "The 1998 classic, rebuilt from the ground up. A boy without a fairy, a stolen throne and seven years lost in one night." },
  { name: "Sonic Unleashed", platform: "xbox360", platform_name: "Xbox 360", box: "https://cdn.thegamesdb.net/images/original/boxart/front/8480-1.jpg", hero: `${MEDIA}unleashedrecomp-hero4k-1e02c728.jpg`,
    mb: 6_710, genres: ["Platformer", "Action"], year: 2008, rating: 8.1, played: 6, minutes: 425, desktop: "unleashedrecomp",
    summary: "Blistering runs across the world by day, brawls as the Werehog by night. Dr. Eggman broke the planet, and Sonic puts it back together." },
  { name: "Super Mario 64", platform: "n64", platform_name: "Nintendo 64", files: [N64, "Super Mario 64 (USA)"], hero: `${MEDIA}ghostship-hero4k-64395514.jpg`,
    mb: 8, genres: ["Platformer"], year: 1996, rating: 9.4, played: 4, minutes: 870, desktop: "ghostship", android: "ghostship",
    summary: "Mario's first steps in 3D, and still a joy to simply run around in. A castle full of paintings, and a hundred and twenty stars behind them." },
  { name: "Star Fox 64", platform: "n64", platform_name: "Nintendo 64", files: [N64, "Star Fox 64 (USA)"], hero: `${MEDIA}starship-hero4k-6866a5a2.jpg`,
    mb: 12, genres: ["Shooter"], year: 1997, rating: 8.8, played: 11, minutes: 215,
    summary: "Fox and his team fly across the Lylat system, one branching route at a time. Short, sharp and made to be replayed." },
  { name: "The Legend of Zelda: Majora's Mask", platform: "n64", platform_name: "Nintendo 64", files: [N64, "Legend of Zelda, The - Majora's Mask (USA)"], hero: `${MEDIA}2ship2harkinian-hero-2d21c66f.jpg`,
    mb: 32, genres: ["Action", "Adventure"], year: 2000, rating: 9.2, played: 5, minutes: 1_310, desktop: "2ship2harkinian",
    summary: "Three days until the moon falls on Termina. Live them again and again, helping the town one mask at a time." },
  { name: "Banjo-Kazooie", platform: "n64", platform_name: "Nintendo 64", files: [N64, "Banjo-Kazooie (USA)"], hero: `${MEDIA}banjorecomp-hero4k-2977ff20.jpg`,
    mb: 16, genres: ["Platformer", "Adventure"], year: 1998, rating: 9.0, played: 14, minutes: 540, desktop: "banjorecomp",
    summary: "A bear and a bird with a backpack climb, fly and collect their way through Gruntilda's lair to rescue Tooty." },
  { name: "Mario Kart 64", platform: "n64", platform_name: "Nintendo 64", files: [N64, "Mario Kart 64 (USA)"], hero: `${MEDIA}spaghettikart-hero4k-da40917a.jpg`,
    mb: 12, genres: ["Racing"], year: 1996, rating: 8.5, played: 7, minutes: 395, desktop: "spaghettikart", android: "spaghettikart",
    summary: "Eight racers, items flying everywhere and some of the best battle arenas ever made. Four players on one screen." },
  { name: "Chrono Trigger", platform: "snes", platform_name: "SNES", files: [SN, "Chrono Trigger (USA)"], hero: `${MEDIA}belthasarproject-hero4k-30210c9f.jpg`,
    mb: 4, genres: ["RPG"], year: 1995, rating: 9.5, played: 8, minutes: 1_312, desktop: "snes9x", android: "retroarch",
    summary: "A group of friends travels through time to stop a disaster far in the future. Fast battles, many endings and a soundtrack people still hum." },
  { name: "Super Metroid", platform: "snes", platform_name: "SNES", files: [SN, "Super Metroid (Japan, USA) (En,Ja)"], hero: `${MEDIA}supermetroidrecomp-hero4k-755f35fd.jpg`,
    mb: 3, genres: ["Action", "Adventure"], year: 1994, rating: 9.4, played: 9, minutes: 520, desktop: "snes9x", android: "retroarch",
    summary: "Samus lands on Zebes again to recover the last Metroid. A dark, quiet world opens up one upgrade at a time, rewarding curiosity and sequence breaks." },
  { name: "Castlevania: Symphony of the Night", platform: "psx", platform_name: "PlayStation", files: [PS, "Castlevania - Symphony of the Night (USA)"], hero: `${MEDIA}symphonyrecomp-hero4k-f429d2e5.jpg`,
    mb: 480, genres: ["Action", "RPG"], year: 1997, rating: 9.3, played: 10, minutes: 780, desktop: "duckstation", android: "retroarch",
    summary: "Alucard wakes to find Dracula's castle back. Explore, level up and find the secret that turns the whole map upside down." },
  { name: "Metroid Prime", platform: "ngc", platform_name: "GameCube", files: [GC, "Metroid Prime (USA)"], hero: `${MEDIA}metroidprimeportvr-hero4k-7e59ed52.jpg`,
    mb: 1_390, genres: ["Shooter", "Adventure"], year: 2002, rating: 9.4, played: 6.5, minutes: 955, desktop: "dolphin", android: "dolphin",
    summary: "Samus's world seen from inside her visor. Rain on the glass, ruins to scan and a planet that slowly makes sense." },
  { name: "F-Zero GX", platform: "ngc", platform_name: "GameCube", files: [GC, "F-Zero GX (USA)"], hero: `${MEDIA}f-zero-glinux-hero4k-514f4e65.jpg`,
    mb: 1_390, genres: ["Racing"], year: 2003, rating: 8.9, played: 21, minutes: 260, desktop: "dolphin",
    summary: "Thirty machines at two thousand kilometres an hour. Merciless, beautiful and still the fastest game around." },
  { name: "Shadow of the Colossus", platform: "ps2", platform_name: "PlayStation 2", files: [PS2, "Shadow of the Colossus (USA)"], hero: `${MEDIA}shadowofthecolossuspc-hero4k-e14c83ef.jpg`,
    mb: 2_870, genres: ["Adventure"], year: 2005, rating: 9.1, played: 16, minutes: 410, desktop: "pcsx2",
    summary: "An empty land, a horse and sixteen giants. Each one is a puzzle, a climb and a small tragedy." },
  { name: "Paper Mario", platform: "n64", platform_name: "Nintendo 64", files: [N64, "Paper Mario (USA)"], hero: `${MEDIA}paperboat-hero-a35f90ac.jpg`,
    mb: 40, genres: ["RPG"], year: 2000, rating: 9.0, played: 26, minutes: 1_020,
    summary: "A storybook adventure with a paper-thin Mario, a cast of odd companions and battles staged like theatre." },
  { name: "Super Mario World", platform: "snes", platform_name: "SNES", files: [SN, "Super Mario World (USA)"], hero: `${MEDIA}supermarioworldrecomp-hero4k-5caa25a9.jpg`,
    mb: 1, genres: ["Platformer"], year: 1990, rating: 9.4, played: 13, minutes: 690, desktop: "snes9x", android: "retroarch",
    summary: "Mario meets Yoshi in Dinosaur Land. Ninety-six exits, a cape and secrets under every other block." },
  { name: "The Legend of Zelda: The Minish Cap", platform: "gba", platform_name: "Game Boy Advance", files: [GBA, "Legend of Zelda, The - The Minish Cap (USA)"], hero: `${MEDIA}mincap-hero4k-f947b975.jpg`,
    mb: 16, genres: ["Action", "Adventure"], year: 2004, rating: 8.9, played: 15, minutes: 480, desktop: "mgba", android: "retroarch",
    summary: "Link shrinks to the size of a Picori to explore Hyrule from underneath, with a talking hat for company." },
  { name: "Pokémon Emerald", platform: "gba", platform_name: "Game Boy Advance", files: [GBA, "Pokemon - Emerald Version (USA, Europe)"], hero: `${MEDIA}emeraldrecomp-hero4k-924396d7.jpg`,
    mb: 16, genres: ["RPG"], year: 2004, rating: 8.9, played: 18, minutes: 2_754, desktop: "mgba", android: "retroarch",
    summary: "Catch, train and trade across Hoenn, then take on the Battle Frontier. The most complete version of the third generation." },
  { name: "Crash Bandicoot", platform: "psx", platform_name: "PlayStation", files: [PS, "Crash Bandicoot (USA)"], hero: `${MEDIA}c1-hero4k-f94577bf.jpg`,
    mb: 512, genres: ["Platformer"], year: 1996, rating: 8.1, played: 30, minutes: 185, desktop: "duckstation",
    summary: "A marsupial with a spin attack takes on Dr. Neo Cortex across jungles, ruins and factories, one crate at a time." },
  { name: "Spyro the Dragon", platform: "psx", platform_name: "PlayStation", files: [PS, "Spyro the Dragon (USA)"], hero: `${MEDIA}spyro-recomp-trilogy-hero_web-67005ac2.jpg`,
    mb: 640, genres: ["Platformer"], year: 1998, rating: 8.3, played: 34, minutes: 310, desktop: "duckstation",
    summary: "A small purple dragon glides and charges across six homeworlds to free his frozen elders." },
  { name: "Sonic the Hedgehog 2", platform: "genesis", platform_name: "Genesis / Mega Drive", files: [MD, "Sonic The Hedgehog 2 (World)"], hero: `${MEDIA}sonicthehedgehog2recomp-hero-12a8b95f.jpg`,
    mb: 1, genres: ["Platformer"], year: 1992, rating: 8.6, played: 40, minutes: 140, desktop: "retroarch", android: "retroarch",
    summary: "Sonic and Tails race through Emerald Hill and beyond to stop Robotnik's Death Egg. Faster than the first, with spin dash and two players." },
  { name: "Tetris", platform: "gb", platform_name: "Game Boy", files: [GB, "Tetris (World) (Rev 1)"], hero: `${MEDIA}tetrisgbrecomp-hero-196fd485.jpg`,
    mb: 1, genres: ["Puzzle"], year: 1989, rating: 8.8, played: 45, minutes: 230, desktop: "mgba", android: "retroarch",
    summary: "Falling blocks, one more line. The handheld classic that sold the Game Boy." },
];

const way = (s: Sample) => (onAndroid ? s.android : s.desktop);
const id = (i: number) => `romm:${i + 1}`;

export const showcaseGames: Game[] = samples.map((s, i) => ({
  id: id(i), name: s.name, platform: s.platform, platform_name: s.platform_name, size: s.mb * 1024 * 1024,
  cover: null, has_cover: true, downloaded: !!way(s), deletable: true,
  last_played: s.played === null ? null : Math.floor(Date.now() / 1000 - s.played * DAY),
}));
/** The way each game on this device is played. */
export const showcaseChoices = samples.flatMap((s, i): [string, string][] => (way(s) ? [[id(i), way(s)!]] : []));
export const showcaseBox = (i: number) => samples[i].box ?? libretro(samples[i].files![0], "Named_Boxarts", samples[i].files![1]);
export const showcaseHero = (title: string) => samples.find((s) => s.name === title)?.hero ?? null;
export const showcaseDetails = (i: number) => {
  const s = samples[i];
  const [system, file] = s.files ?? [];
  return {
    summary: s.summary, rating: s.rating, genres: s.genres, release_year: s.year, minutes_played: s.minutes,
    screenshots: file ? ["Named_Snaps", "Named_Titles"].map((f) => libretro(system!, f, file)) : [s.hero],
  };
};
/** The box of a game a port plays, for consoles libretro's box art isn't found for by title. */
export const showcaseCover = (platform: string, title: string) => {
  const i = samples.findIndex((s) => s.platform === platform && s.name === title);
  return i < 0 ? null : showcaseBox(i);
};

type Port = [id: string, name: string, method: StoreItem["method"], game: string, repo: string, description: string, art: [cover: string, hero: string, logo: string] | null, added: number | null, players: number, rating: [recommended: number, reviews: number] | null, on: "desktop" | "android" | "both", more?: Partial<StoreItem>];
// Names, players, ratings and pictures as Quiver and RecompLauncher listed them on 2026-12-26.
const ports: Port[] = [
  ["zeldawwhdrecomp", "Wind Waker HD Recomp", "recomp", "The Legend of Zelda: The Wind Waker HD", "ZeldaWWHDRecomp/ZeldaWWHDRecomp", "The Wind Waker HD running natively on PC and Android, by static recompilation.", ["cover-50fd118a", "hero4k-a95a4009", "logo-7adbed8e"], 61, 2_297, [41, 52], "both", { ai: "generated", requires: "Your own USA, European or Japanese copy, without its update." }],
  ["dusklight", "Dusklight", "decomp", "The Legend of Zelda: Twilight Princess", "TwilitRealm/dusklight", "Twilight Princess running natively on PC and mobile, with fixes and improvements.", ["cover-c58ce17f", "hero4k-0d972fb2", "logo-fb061ad1"], 61, 3_731, [124, 132], "both", { requires: "Your own GameCube copy." }],
  // The Romora Addon lists these two, without pictures: their game's box shows, as in the app.
  ["longshot", "Longshot", "recomp", "The Legend of Zelda: Ocarina of Time", "MagicBeanDev/Longshot", "Ocarina of Time (Switch 2) running natively on Windows and Linux, built on your PC from your own copy of the game.", null, null, 0, null, "desktop", { requires: "Your own Switch 2 copy." }],
  ["banana-native", "Banana Native", "recomp", "The Legend of Zelda: Ocarina of Time", "Wick3dPhant0m/BananaNative", "Runs Nintendo Switch 2 games natively on Android.", null, null, 0, null, "android"],
  ["unleashedrecomp", "Unleashed Recompiled", "recomp", "Sonic Unleashed", "hedge-dev/UnleashedRecomp", "The Xbox 360 version of Sonic Unleashed, recompiled to run natively on PC.", ["cover-5ce42ae0", "hero4k-1e02c728", "logo-3ca562d4"], 61, 1_708, [24, 26], "desktop"],
  ["ghostship", "Ghostship", "decomp", "Super Mario 64", "HarbourMasters/Ghostship", "Super Mario 64 as a native game, with widescreen, high frame rates and mods.", ["cover-3b20034f", "hero4k-64395514", "logo-35131f2f"], 61, 1_758, [20, 33], "both"],
  ["starship", "Starship", "decomp", "Star Fox 64", "HarbourMasters/Starship", "Star Fox 64 as a native PC game, with widescreen and high frame rates.", ["cover-3f277e3b", "hero4k-6866a5a2", "logo-f15d0c95"], 61, 448, [8, 8], "desktop"],
  ["2ship2harkinian", "2 Ship 2 Harkinian", "decomp", "The Legend of Zelda: Majora's Mask", "2ship2harkinian/2ship2harkinian", "Majora's Mask as a native PC game, with high resolutions, widescreen and enhancements.", ["cover-d5769dba", "hero-2d21c66f", "logo-e5ad15c3"], 61, 1_436, [32, 33], "desktop"],
  ["zelda64recomp", "Zelda 64: Recompiled", "recomp", "The Legend of Zelda: Majora's Mask", "Zelda64Recomp/Zelda64Recomp", "Majora's Mask as a native PC game: widescreen, high frame rates, mods and modern controls.", ["cover-3c1c37be", "hero4k-c89eaa93", "logo-3fbf28fa"], 61, 677, [10, 10], "desktop"],
  ["banjorecomp", "Banjo: Recompiled", "recomp", "Banjo-Kazooie", "BanjoRecomp/BanjoRecomp", "Banjo-Kazooie recompiled to run natively on PC, with widescreen, high frame rates and mods.", ["cover-7494ba55", "hero4k-2977ff20", "logo-f4acf5ec"], 61, 668, [31, 32], "desktop"],
  ["lighthouse", "Lighthouse", "decomp", "Banjo-Kazooie", "HarbourMasters/Lighthouse", "A Banjo-Kazooie port with online play, romhack support and a built-in randomizer.", ["cover-84e81c96", "hero4k-9b8e0d96", "logo-e06e27d8"], 55, 98, [6, 6], "desktop"],
  ["spaghettikart", "SpaghettiKart", "decomp", "Mario Kart 64", "HarbourMasters/SpaghettiKart", "Mario Kart 64 as a native game, with widescreen, high frame rates and mods.", ["cover-d7e5b12e", "hero4k-da40917a", "logo-60f208c0"], 61, 1_062, [14, 16], "both", { ai: "assisted" }],
  ["mariokart64recomp", "Mario Kart 64: Recompiled", "recomp", "Mario Kart 64", "sonicdcer/MarioKart64Recomp", "Mario Kart 64 as a native PC game, built by static recompilation.", ["cover-acb69136", "hero4k-02a47d7a", "logo-c5852f7d"], 56, 295, [7, 7], "desktop"],
  ["paperboat", "PaperBoat", "decomp", "Paper Mario", "HarbourMasters/PaperBoat", "A native port of Paper Mario, by the team behind Ship of Harkinian.", ["cover-e3f0d622", "hero-a35f90ac", "logo-d39e7d4f"], 60, 586, null, "desktop"],
];
type Emulator = [id: string, name: string, systems: string[], repo: string, icon: string, description: string, on: "desktop" | "android" | "both"];
const emulators: Emulator[] = [
  ["cemu", "Cemu", ["wiiu"], "cemu-project/Cemu", "src/resource/logo_icon.png", "Wii U emulator.", "both"],
  ["dolphin", "Dolphin", ["ngc", "wii"], "dolphin-emu/dolphin", "Data/dolphin-emu.png", "GameCube and Wii emulator.", "both"],
  ["retroarch", "RetroArch", ["gb", "gbc", "gba", "nes", "snes", "n64", "genesis", "sms", "psx"], "libretro/RetroArch", "media/com.libretro.RetroArch.svg", "One program for many classic consoles.", "both"],
  ["duckstation", "DuckStation", ["psx"], "stenzek/duckstation", "scripts/appimage/org.duckstation.DuckStation.png", "Fast, accurate PlayStation emulator.", "desktop"],
  ["pcsx2", "PCSX2", ["ps2"], "PCSX2/pcsx2", "bin/resources/icons/AppIconLarge.png", "PlayStation 2 emulator.", "desktop"],
  ["armsx2", "ARMSX2", ["ps2"], "ARMSX2/ARMSX2", "bin/resources/icons/AppIconLarge.png", "PlayStation 2 emulator for Android.", "android"],
  ["snes9x", "Snes9x", ["snes"], "snes9xgit/snes9x", "gtk/data/snes9x.svg", "Super Nintendo emulator.", "desktop"],
  ["mgba", "mGBA", ["gba", "gb", "gbc"], "mgba-emu/mgba", "res/mgba-256.png", "Game Boy Advance, Game Boy and Game Boy Color emulator.", "desktop"],
  ["gopher64", "Gopher64", ["n64"], "gopher64/gopher64", "data/icon/gopher64.png", "Fast, easy Nintendo 64 emulator.", "both"],
  ["azahar", "Azahar", ["3ds"], "azahar-emu/azahar", "dist/azahar.png", "Nintendo 3DS emulator.", "both"],
  ["melonds", "melonDS", ["nds"], "melonDS-emu/melonDS", "res/icon/melon_192x192.png", "Nintendo DS emulator.", "both"],
  ["ppsspp", "PPSSPP", ["psp"], "hrydgard/ppsspp", "icons/icon-512.svg", "PlayStation Portable emulator.", "both"],
];
const here = (on: string) => on === "both" || on === (onAndroid ? "android" : "desktop");
const platformOf = (game: string) => samples.find((s) => s.name === game)!.platform;

/** In-game pictures of the game a port plays. */
const shotsOf = (game: string) => { const f = samples.find((s) => s.name === game)?.files; return f ? ["Named_Snaps", "Named_Titles"].map((folder) => libretro(f[0], folder, f[1])) : []; };
/** The ports' own releases, for the ones whose versions are shown (GitHub, 2026-12-26). */
const releases: Record<string, [version: string, date: string, mb: number][]> = {
  zeldawwhdrecomp: [["v0.6.2", "2026-12-10", 89.7], ["v0.6.1", "2026-12-08", 88.6], ["v0.6.0", "2026-12-08", 88.6], ["v0.5.3", "2026-11-27", 78.3]],
  dusklight: [["v2.0.4", "2026-12-18", 54.7], ["v2.0.3", "2026-09-30", 56], ["v2.0.2", "2026-09-25", 56.1], ["v2.0.1", "2026-09-20", 56.1]],
  paperboat: [["1.0.3", "2026-10-11", 27.5], ["1.0.2", "2026-09-28", 24.6], ["1.0.1", "2026-09-17", 24.2], ["1.0.0", "2026-09-17", 24.2]],
};
export const showcaseVersions = (id: string) => (showcase ? releases[id] : undefined)?.map(([version, date, mb]) => (
  { version, channel: "stable" as const, published: Date.parse(date) / 1000, size: mb * 1_000_000, installed: false, current: false }));

export const showcaseStore: StoreItem[] = [
  ...ports.filter((p) => here(p[10])).map(([id, name, method, game, repo, description, art, added, players, rating, , more]): StoreItem => ({
    id, name, kind: "port", method, requires: null, description, homepage: null, systems: [], games: [{ platform: platformOf(game), title: game }],
    added: added === null ? null : day(added), popularity: players || null, source: { repo }, rating: rating && { score: (5 * rating[0]) / rating[1], count: rating[1] },
    ...(art && { pictures: { cover: `${MEDIA}${id}-${art[0]}.jpg`, hero: `${MEDIA}${id}-${art[1]}.jpg`, logo: `${MEDIA}${id}-${art[2]}.png`, screenshots: shotsOf(game) } }), ...more,
  })),
  ...emulators.filter((e) => here(e[6])).map(([id, name, systems, repo, icon, description], i): StoreItem => ({
    id, name, kind: "emulator", method: null, requires: null, description, homepage: null, systems, games: [],
    art: `https://raw.githubusercontent.com/${repo}/HEAD/${icon}`, source: { repo }, added: day(400), popularity: 9_000 - i * 400,
  })),
];
/** Listed by Romora's own Addon rather than Quiver. */
export const romoraOnly = new Set(["longshot", "banana-native"]);
