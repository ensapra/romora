// Games: the list, covers, artwork and details.
import type { CoverQuery, ArtworkOption } from "../api";
import { emit, NOT_MINE } from "./core";
import { palette, coverArt, boxArt, realArt, games, summaries, details } from "./sampleGames";
import { storeItems } from "./sampleStore";
import { savedSetup, rommDown, currentRommAccount } from "./setup";
import { addons } from "./addons";
import { savesNotHere } from "./saves";

const artworkChoices = new Map<string, string>();
const customArtwork = new Map<string, string>();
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
// What the libretro thumbnails covers Addon answers in the app (addons/libretro-thumbnails/covers.rhai),
// so previews show the same pictures. The preview has no Addon host.
const PREVIEW_SYSTEMS: Record<string, string> = {
  nes: "Nintendo - Nintendo Entertainment System", snes: "Nintendo - Super Nintendo Entertainment System", n64: "Nintendo - Nintendo 64",
  gb: "Nintendo - Game Boy", gbc: "Nintendo - Game Boy Color", gba: "Nintendo - Game Boy Advance", nds: "Nintendo - Nintendo DS",
  "3ds": "Nintendo - Nintendo 3DS", ngc: "Nintendo - GameCube", wii: "Nintendo - Wii", psx: "Sony - PlayStation", ps2: "Sony - PlayStation 2",
  psp: "Sony - PlayStation Portable", genesis: "Sega - Mega Drive - Genesis", sms: "Sega - Master System - Mark III", dc: "Sega - Dreamcast",
  saturn: "Sega - Saturn", tg16: "NEC - PC Engine - TurboGrafx 16",
};
export function previewCovers(q: CoverQuery): string[] {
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
export function wallpaperArt(source: string, title: string) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080"><defs><linearGradient id="sky"><stop stop-color="#172746"/><stop offset="1" stop-color="#38817d"/></linearGradient></defs><rect width="1920" height="1080" fill="url(#sky)"/><circle cx="1450" cy="320" r="180" fill="#d5e4d8"/><path d="M0 1080L700 350 1100 900 1450 500 1920 1080" fill="#112b33"/><metadata>${source}: ${title.replace(/[<&]/g, "")}</metadata></svg>`;
  return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
}
let announcedSaves = false;
/** RomM's game list has been read once, so it still shows while RomM is gone. */
let listed = false;

/** Answers `cmd`, or `NOT_MINE` when it belongs to another part. */
export async function gamesCommands<T>(cmd: string, args: any): Promise<T | typeof NOT_MINE> {
  switch (cmd) {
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
    case "list_games":
      // Like the app: without RomM, only a list seen before can still be shown.
      if (rommDown() && currentRommAccount() && (args.refresh || !listed)) throw rommDown();
      listed = true;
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
    case "romm_game_id":
      return (String(args.id).startsWith("romm:") ? args.id : null) as T;
    case "console_names":
      return { "philips-cd-i": "Philips CD-i", mobile: "Legacy Mobile Device", win: "Windows", ps5: "PlayStation 5", arcade: "Arcade" } as T;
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
    default:
      return NOT_MINE;
  }
}
