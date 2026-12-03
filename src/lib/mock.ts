// Sample backend for the web preview. Nothing here talks to a real server.
import type { Game, SetupState } from "./api";

type Listener = (payload: any) => void;
const listeners: Record<string, Set<Listener>> = {};
const emit = (event: string, payload: unknown) => listeners[event]?.forEach((l) => l(payload));

export function on(event: string, cb: Listener): () => void {
  (listeners[event] ??= new Set()).add(cb);
  return () => listeners[event].delete(cb);
}

const KEY = "romora-preview-setup";
let memory: any = null;
function store(value: any) {
  memory = value;
  try {
    if (value) localStorage.setItem(KEY, JSON.stringify(value));
    else localStorage.removeItem(KEY);
  } catch {}
}
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

const palette = [
  ["#3ddc84", "#0e8a43"],
  ["#5b8def", "#243b73"],
  ["#f2a65a", "#8a4b12"],
  ["#e5596b", "#6e1a2a"],
  ["#a78bfa", "#3b2a73"],
  ["#2dd4bf", "#0f5f57"],
];

function coverArt(title: string, i: number): string {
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

const titles: [string, string, string][] = [
  ["Skyward Drift", "snes", "Super Nintendo"],
  ["Pixel Harbor", "gba", "Game Boy Advance"],
  ["Neon Rally 64", "n64", "Nintendo 64"],
  ["Crystal Depths", "psx", "PlayStation"],
  ["Orbit Runners", "snes", "Super Nintendo"],
  ["Ember Knight", "gba", "Game Boy Advance"],
  ["Tidal Quest", "n64", "Nintendo 64"],
  ["Moonlit Garden", "psx", "PlayStation"],
  ["Turbo Sprout", "genesis", "Sega Genesis"],
  ["Paper Comets", "gb", "Game Boy"],
  ["Iron Lanterns", "psx", "PlayStation"],
  ["Cloud Atlas Racer", "n64", "Nintendo 64"],
];

const games: Game[] = titles.map(([name, platform, platform_name], i) => ({
  id: `romm:${i + 1}`,
  name,
  platform,
  platform_name,
  size: [4, 16, 32, 512, 8, 16, 64, 640, 2, 1, 480, 32][i] * 1024 * 1024,
  cover: null,
  has_cover: true,
  downloaded: i % 4 === 1,
  deletable: true,
}));

function setup(): SetupState {
  let saved: any = null;
  try {
    saved = JSON.parse(localStorage.getItem(KEY) ?? "null");
  } catch {
    saved = memory;
  }
  return {
    source: saved?.source ?? null,
    romm_url: saved?.url ?? null,
    username: saved?.username ?? null,
    local_path: saved?.path ?? null,
    download_dir: "C:\\Users\\you\\AppData\\Roaming\\dev.romora.app\\roms",
    can_pick_folder: true,
  };
}

const active = new Map<string, number>();

export function pickFolder(): Promise<string | null> {
  return Promise.resolve("D:\\Games\\ROMs");
}

export async function call<T>(cmd: string, args: any = {}): Promise<T> {
  await sleep(cmd === "list_games" ? 500 : 250);
  switch (cmd) {
    case "setup_state":
      return setup() as T;
    case "romm_probe": {
      const url = String(args.url).trim();
      if (!url.includes(".") && !url.includes("localhost")) throw "Could not reach that address";
      return { url: url.startsWith("http") ? url : `https://${url}`, version: "5.4.1" } as T;
    }
    case "romm_login":
      if (!args.password) throw "Wrong username or password";
      store({ source: "romm", url: args.url, username: args.username });
      return undefined as T;
    case "set_local_folder":
      store({ source: "local", path: args.path });
      return { platforms: 5, games: 12 } as T;
    case "reset_setup":
      store(null);
      return undefined as T;
    case "list_games":
      return games.map((g) => ({ ...g })) as T;
    case "game_cover": {
      const i = games.findIndex((g) => g.id === args.id);
      return coverArt(games[i].name, i) as T;
    }
    case "game_details": {
      const i = games.findIndex((g) => g.id === args.id);
      const played = [0, 754, 95, 0, 1312, 48, 0, 2210, 12, 0, 380, 64][i];
      const day = 86_400_000;
      return {
        summary:
          `${games[i].name} is sample data for this preview. A real game shows its description from RomM here: ` +
          "the story, what kind of game it is and what makes it worth playing. Long descriptions are cut to a few " +
          "lines, with a button to read the rest, so the panel stays calm and quick to scan with a controller.",
        rating: [8.7, 9.1, 7.4, 8.2, 6.9, 9.4, 7.8, 8.8, 6.5, 7.1, 8.0, 7.6][i],
        genres: [["Platformer", "Adventure"], ["RPG"], ["Racing"], ["Action", "Puzzle"]][i % 4],
        release_year: 1992 + i,
        last_played: played ? new Date(Date.now() - (i + 1) * 2 * day).toISOString() : null,
        minutes_played: played,
        latest_save: played ? new Date(Date.now() - (i + 1) * 2 * day).toISOString() : null,
        latest_save_name: played ? `${games[i].name}.srm` : null,
      } as T;
    }
    case "download_game": {
      const g = games.find((x) => x.id === args.id)!;
      let received = 0;
      const total = g.size;
      const step = total / (20 + Math.random() * 30);
      const timer = window.setInterval(() => {
        received = Math.min(total, received + step);
        emit("download-progress", { id: g.id, received, total });
        if (received >= total) {
          clearInterval(timer);
          active.delete(g.id);
          g.downloaded = true;
          emit("download-finished", { id: g.id, error: null, cancelled: false });
        }
      }, 200);
      active.set(g.id, timer);
      return undefined as T;
    }
    case "cancel_download": {
      const t = active.get(args.id);
      if (t) clearInterval(t);
      active.delete(args.id);
      emit("download-finished", { id: args.id, error: null, cancelled: true });
      return undefined as T;
    }
    case "delete_local":
      games.find((g) => g.id === args.id)!.downloaded = false;
      return undefined as T;
    default:
      throw `Preview has no mock for ${cmd}`;
  }
}
