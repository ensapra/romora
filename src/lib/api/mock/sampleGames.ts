// The sample library and its made-up covers.
import type { Game } from "../api";
import { DAY } from "./core";
import { showcase, showcaseBox, showcaseGames } from "./showcase";

export const palette = [
  ["#3ddc84", "#0e8a43"],
  ["#5b8def", "#243b73"],
  ["#f2a65a", "#8a4b12"],
  ["#e5596b", "#6e1a2a"],
  ["#a78bfa", "#3b2a73"],
  ["#2dd4bf", "#0f5f57"],
];
export function coverArt(title: string, i: number): string {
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
export const boxArt = (i: number) =>
  showcase
    ? showcaseBox(i)
    : titles[i]
    ? `https://raw.githubusercontent.com/libretro-thumbnails/${titles[i][3]}/master/Named_Boxarts/${encodeURIComponent(titles[i][4])}.png`
    : `https://raw.githubusercontent.com/libretro-thumbnails/${GBA}/master/Named_Boxarts/${encodeURIComponent("Pokemon - FireRed Version (USA, Europe)")}.png`;
// `?plainart` keeps the drawn covers, so UI tests never wait on the network.
export const realArt = typeof location !== "undefined" && !location.search.includes("plainart");
/** Days since each sample game was last played; null = never. */
const playedDaysAgo = [5, 4, 20, null, 9, 3, 1, 30, 40, 12, 25, 45];
export const games: Game[] = showcase ? showcaseGames : titles.map(([name, platform, platform_name], i) => ({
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
if (!showcase) games.push({
  id: "save:gba/Pokemon FireRed", name: "Pokémon FireRed", platform: "gba", platform_name: "Game Boy Advance",
  size: 0, cover: null, has_cover: true, downloaded: false, deletable: false,
  last_played: null, save_only: true,
});
// Short descriptions in our own words, with the real genres and release years.
export const summaries = [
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
export const details: [string[], number][] = [
  [["Action", "Adventure"], 1994], [["RPG"], 2004], [["Racing"], 1996], [["Platformer"], 1996],
  [["RPG"], 1995], [["Action", "Adventure"], 2004], [["Action", "Adventure"], 2000], [["Platformer"], 1998],
  [["Platformer"], 1992], [["Puzzle"], 1989], [["Action", "RPG"], 1997], [["Platformer", "Adventure"], 1998],
];
