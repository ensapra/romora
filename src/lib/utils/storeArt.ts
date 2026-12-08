// Store pictures, fetched from where they live each time they're shown (the webview's own cache
// aside); none are bundled or kept by Romora. With none found, the tile keeps its placeholder.
import type { StoreItem } from "$lib/api/api";
import { libretroSystem } from "./consoles";

/** Where an entry's app icon may be, best first: the one Android shows for the app
 * (`deviceIcon`, a PNG data URL), the one its Addon gives, then the App icons Addon's places. */
export function appIconUrls(item: StoreItem, deviceIcon?: string | null): string[] {
  const own = deviceIcon?.startsWith("data:image/png;base64,") ? [deviceIcon] : [];
  return [...own, ...[item.art, ...(item.icons ?? [])].filter((u): u is string => !!u && /^https:\/\//.test(u))];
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

function thumbnailUrls(kind: "Named_Titles" | "Named_Boxarts", platform: string, title: string, regions: string[]): string[] {
  const system = libretroSystem(platform);
  if (!system) return [];
  // libretro swaps these characters for "_" in file names.
  const file = (n: string) => n.replace(/[&*/:`<>?\\|"]/g, "_");
  return noIntroNames(title).flatMap((n) =>
    regions.map((r) => `${THUMBNAILS}${encodeURIComponent(system)}/${kind}/${encodeURIComponent(file(`${n} ${r}`))}.png`),
  );
}

/** Title-screen pictures to try for a ported game, best guess first. */
export const bannerUrls = (platform: string, title: string) => thumbnailUrls("Named_Titles", platform, title, REGIONS);

/** Box art to try for a ported game's upright tile: fewer guesses, since a tile waits on each miss. */
export const boxartUrls = (platform: string, title: string) => thumbnailUrls("Named_Boxarts", platform, title, REGIONS.slice(0, 3));
