// A few of the best-known games per console, for the Store banner when the player has none for
// an emulator's console. File names are libretro-thumbnails' (checked to exist); the box art is
// fetched when shown, never kept.
import { libretroSystem } from "./consoles";
import { THUMBNAILS } from "./storeArt";

const famous: Record<string, string[]> = {
  "Nintendo - Nintendo Entertainment System": ["Super Mario Bros. 3 (USA)", "Legend of Zelda, The (USA)", "Metroid (USA)"],
  "Nintendo - Super Nintendo Entertainment System": ["Super Mario World (USA)", "Legend of Zelda, The - A Link to the Past (USA)", "Chrono Trigger (USA)"],
  "Nintendo - Nintendo 64": ["Super Mario 64 (USA)", "Legend of Zelda, The - Ocarina of Time (USA)", "Mario Kart 64 (USA)"],
  "Nintendo - Game Boy": ["Super Mario Land (World)", "Legend of Zelda, The - Link's Awakening (USA, Europe)"],
  "Nintendo - Game Boy Color": ["Legend of Zelda, The - Oracle of Seasons (Europe) (En,Fr,De,Es,It)", "Super Mario Bros. Deluxe (USA, Europe)"],
  "Nintendo - Game Boy Advance": ["Legend of Zelda, The - The Minish Cap (USA)", "Metroid Fusion (USA)", "Mario Kart - Super Circuit (USA)"],
  "Nintendo - Nintendo DS": ["New Super Mario Bros. (USA)", "Mario Kart DS (USA) (En,Fr,De,Es,It)", "Legend of Zelda, The - Phantom Hourglass (Europe) (En,Fr,De,Es,It)"],
  "Nintendo - Nintendo 3DS": ["Legend of Zelda, The - A Link Between Worlds (Europe) (En,Fr,De,Es,It)", "Mario Kart 7 (USA)"],
  "Nintendo - GameCube": ["Metroid Prime (USA)", "Super Smash Bros. Melee (USA)", "Pikmin (USA)"],
  "Nintendo - Wii": ["Super Mario Galaxy (USA)", "Mario Kart Wii (USA)", "Legend of Zelda, The - Twilight Princess (USA)"],
  "Sony - PlayStation": ["Crash Bandicoot (USA)", "Spyro the Dragon (USA)", "Castlevania - Symphony of the Night (USA)"],
  "Sony - PlayStation 2": ["Shadow of the Colossus (USA)", "Ico (USA)", "Kingdom Hearts (USA)"],
  "Sony - PlayStation Portable": ["God of War - Chains of Olympus (USA)", "Patapon (USA)"],
  "Sega - Mega Drive - Genesis": ["Sonic The Hedgehog 2 (USA)", "Streets of Rage 2 (USA)", "Gunstar Heroes (USA)"],
  "Sega - Master System - Mark III": ["Alex Kidd in Miracle World (USA, Europe)", "Phantasy Star (USA, Europe)"],
  "Sega - Dreamcast": ["Sonic Adventure (USA)", "Jet Grind Radio (USA)", "Crazy Taxi (USA)"],
  "Sega - Saturn": ["NiGHTS into Dreams... (Europe)", "Panzer Dragoon Saga (USA) (Disc 1)", "Sega Rally Championship (USA)"],
  "NEC - PC Engine - TurboGrafx 16": ["Bonk's Adventure (USA)", "R-Type (USA)", "Ninja Spirit (USA)"],
};

/** Box art links for a console's best-known games, best first (empty when we know none). */
export function famousCovers(platform: string): string[] {
  const system = libretroSystem(platform);
  if (!system) return [];
  return (famous[system] ?? []).map((f) => `${THUMBNAILS}${encodeURIComponent(system)}/Named_Boxarts/${encodeURIComponent(f)}.png`);
}
