// Store pictures, fetched from where they live each time they're shown (the webview's own cache
// aside); none are bundled or kept by Romora. With none found, the tile keeps its placeholder.
import type { StoreItem } from "./api";
import { libretroSystem } from "./consoles";

/** An entry's app icon, from its own GitHub repository. */
export function appIconUrl(item: StoreItem): string | null {
  if (item.art && /^https:\/\//.test(item.art)) return item.art; // sources that give a full link
  const repo = item.source?.github;
  if (!item.art || !repo || item.source?.forge) return null;
  const path = item.art.split("/").map(encodeURIComponent).join("/");
  return `https://raw.githubusercontent.com/${repo}/HEAD/${path}`;
}

export const THUMBNAILS = "https://thumbnails.libretro.com/";
const REGIONS = ["(USA)", "(USA, Europe)", "(World)", "(Europe)", "(Japan, USA)", "(Japan)"];

/**
 * No-Intro style names for a game title, as libretro's thumbnails are named:
 * "The Legend of Zelda: Majora's Mask" becomes "Legend of Zelda, The - Majora's Mask".
 */
export function noIntroNames(title: string): string[] {
  const plain = title.normalize("NFD").replace(/[̀-ͯ]/g, "").trim();
  const [main, ...rest] = plain.split(/:\s+/);
  const moved = /^The\s/i.test(main) ? `${main.slice(4)}, The` : main;
  const joined = [moved, ...rest].join(" - ");
  return [...new Set([joined, [main, ...rest].join(" - ")])];
}

/** Title-screen pictures to try for a ported game, best guess first. */
export function bannerUrls(platform: string, title: string): string[] {
  const system = libretroSystem(platform);
  if (!system) return [];
  // libretro swaps these characters for "_" in file names.
  const file = (n: string) => n.replace(/[&*/:`<>?\\|"]/g, "_");
  return noIntroNames(title).flatMap((n) =>
    REGIONS.map((r) => `${THUMBNAILS}${encodeURIComponent(system)}/Named_Titles/${encodeURIComponent(file(`${n} ${r}`))}.png`),
  );
}
