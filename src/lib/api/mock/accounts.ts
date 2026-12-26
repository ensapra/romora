// GitHub (and what it syncs) and RetroAchievements.
import type { Game } from "../api";
import { NOT_MINE } from "./core";
import { palette, games } from "./sampleGames";
import { showcase } from "./showcase";

// GitHub sign-in and favourites, kept in memory for the preview.
export let githubLogin: string | null = null;
let signInPolls = 0;
export const favourites = new Set<string>(showcase ? ["zeldawwhdrecomp"] : []);
// RetroAchievements in the preview: signed in, with made-up sets for a few games.
export let raUser: string | null = "preview-player";
let raEmulators = true;
function badge(i: number, locked: boolean): string {
  const [a, b] = locked ? ["#3a3f4b", "#23262e"] : palette[i % palette.length];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="64" height="64" rx="10" fill="url(#g)"/><path d="M32 14l5 11 12 1-9 8 3 12-11-6-11 6 3-12-9-8 12-1z" fill="#fff" fill-opacity="${locked ? 0.25 : 0.85}"/></svg>`;
  return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
}
export const raNames = [
  ["First Steps", "Finish the opening stage"],
  ["Collector", "Find 50 gems in one run"],
  ["No Hits", "Beat a boss without taking damage"],
  ["Speed Demon", "Finish world 2 in under 6 minutes"],
  ["Secret Path", "Find a hidden exit"],
  ["Completionist", "Open every chest"],
  ["Night Owl", "Play past midnight in game time"],
  ["Finale", "See the credits"],
];
function raProgress(g: Game) {
  const i = games.indexOf(g);
  const earnedCount = [3, 6, 0, 8, 2, 5][i % 6];
  const achievements = raNames.map(([title, description], n) => {
    const unlocked = n < earnedCount ? new Date(Date.now() - (earnedCount - n) * 86_400_000 * 3).toISOString() : null;
    return { id: 100 + n, title, description, points: [5, 10, 25, 10, 5, 50, 3, 25][n], badge: badge(n, !unlocked), unlocked, hardcore: !!unlocked && n % 2 === 0 };
  });
  achievements.sort((a, b) => (a.unlocked && b.unlocked ? b.unlocked.localeCompare(a.unlocked) : a.unlocked ? -1 : b.unlocked ? 1 : a.id - b.id));
  const earned = achievements.filter((a) => a.unlocked);
  return {
    game_id: 1000 + i,
    title: g.name,
    console: g.platform_name,
    icon: null,
    url: `https://retroachievements.org/game/${1000 + i}`,
    total: achievements.length,
    earned: earned.length,
    earned_hardcore: earned.filter((a) => a.hardcore).length,
    points: achievements.reduce((n, a) => n + a.points, 0),
    points_earned: earned.reduce((n, a) => n + a.points, 0),
    award: earned.length === achievements.length ? "mastered" : null,
    achievements,
  };
}

/** Answers `cmd`, or `NOT_MINE` when it belongs to another part. */
export async function accountsCommands<T>(cmd: string, args: any): Promise<T | typeof NOT_MINE> {
  switch (cmd) {
    case "github_account":
      return { sign_in_available: true, login: githubLogin } as T;
    case "github_sign_in_start":
      signInPolls = 0;
      return { device_code: "mock", user_code: "R0M0-RA42", verification_uri: "https://github.com/login/device", interval: 2, expires_in: 900 } as T;
    case "github_sign_in_poll":
      if (++signInPolls < 3) return { status: "pending", interval: null } as T;
      githubLogin = "preview-player";
      return { status: "done", login: githubLogin } as T;
    case "github_sign_out":
      githubLogin = null;
      return undefined as T;
    case "settings_sync_pull":
      return null as T;
    case "settings_sync_push":
      return undefined as T;
    case "config_sync_read":
      return {} as T;
    case "config_sync_write":
      return [] as T;
    case "set_favourite":
      if (args.favourite) favourites.add(args.id);
      else favourites.delete(args.id);
      return undefined as T;
    case "favourite_choices":
      return Object.fromEntries([...favourites].map((id) => [id, { on: true, at: 0 }])) as T;
    case "merge_favourite_choices":
      return Object.fromEntries([...favourites].map((id) => [id, { on: true, at: 0 }])) as T;
    case "ra_account":
      return { user: raUser, emulators: raEmulators } as T;
    case "ra_sign_in":
      if (!args.user?.trim() || !args.apiKey?.trim()) throw "Enter your user name and web API key";
      if (args.apiKey.trim().length < 8) throw "RetroAchievements did not accept the web API key";
      raUser = args.user.trim();
      raEmulators = !!args.password;
      return { user: raUser, emulators: raEmulators } as T;
    case "ra_sign_out":
      raUser = null;
      raEmulators = false;
      return undefined as T;
    case "ra_game_progress": {
      if (!raUser) return { status: "signed_out" } as T;
      const g = games.find((x) => x.id === args.id)!;
      // RetroAchievements has no sets for these consoles.
      if (showcase && ["wiiu", "switch-2", "xbox360"].includes(g.platform)) return { status: "not_found" } as T;
      if (g.platform === "n64" && g.name.startsWith("Cloud")) return { status: "not_found" } as T;
      return { status: "found", matched_by: g.downloaded ? "hash" : "title", progress: raProgress(g) } as T;
    }
    default:
      return NOT_MINE;
  }
}
