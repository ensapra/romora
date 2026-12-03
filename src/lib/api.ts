// Thin layer over the Rust commands. Outside the app (a plain browser, the web preview)
// it falls back to a mock with sample data so the UI can be viewed anywhere.
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as mock from "./mock";

export type SetupState = {
  source: "romm" | "local" | null;
  romm_url: string | null;
  username: string | null;
  local_path: string | null;
  download_dir: string;
  can_pick_folder: boolean;
};

export type Game = {
  id: string;
  name: string;
  platform: string;
  platform_name: string;
  size: number;
  cover: string | null;
  has_cover: boolean;
  downloaded: boolean;
  deletable: boolean;
};

export type Details = {
  summary: string | null;
  rating: number | null;
  genres: string[];
  release_year: number | null;
  last_played: string | null;
  minutes_played: number | null;
  latest_save: string | null;
  latest_save_name: string | null;
};

export type SaveEntry = {
  game_id: string;
  game: string;
  platform: string;
  file_name: string;
  emulator: string | null;
  size: number;
  updated_at: string;
};

export type StoreItem = {
  id: string;
  name: string;
  kind: "recomp" | "emulator";
  description: string | null;
  homepage: string | null;
  systems: string[];
  games: { platform: string; title: string }[];
};

export type Place = "roms" | "saves" | "emulators" | "recomps";
export type Folder = { place: Place; path: string; default_path: string; is_default: boolean; size: number };
export type MoveProgress = { place: Place; done: number; total: number };
export type Storage = { roms: number; apps: number; covers: number; free: number | null; total: number | null };
export type Installed = { id: string; version: string; file: string; path: string };
export type Download = { version: string; file: string; url: string; size: number };

export type Score = { average: number; votes: number };
export type PlayOption = {
  id: string;
  name: string;
  kind: "recomp" | "emulator";
  score: Score;
  recommended: boolean;
  favourite: boolean;
  my_vote: Vote;
};
export type Vote = "up" | "down" | "none";
export type GithubAccount = { voting_available: boolean; login: string | null };
export type DeviceCode = { device_code: string; user_code: string; verification_uri: string; interval: number; expires_in: number };
export type SignIn = { status: "pending"; interval: number | null } | { status: "done"; login: string };

export type ServerInfo = { url: string; version: string | null };
export type FolderScan = { platforms: number; games: number };
export type Progress = { id: string; received: number; total: number };
export type Finished = { id: string; error: string | null; cancelled: boolean };

export const inApp = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const call = <T>(cmd: string, args?: Record<string, unknown>): Promise<T> =>
  inApp ? invoke<T>(cmd, args) : mock.call<T>(cmd, args);

export const api = {
  setupState: () => call<SetupState>("setup_state"),
  rommProbe: (url: string) => call<ServerInfo>("romm_probe", { url }),
  rommLogin: (url: string, username: string, password: string) =>
    call<void>("romm_login", { url, username, password }),
  setLocalFolder: (path: string) => call<FolderScan>("set_local_folder", { path }),
  resetSetup: () => call<void>("reset_setup"),
  listGames: (refresh = false) => call<Game[]>("list_games", { refresh }),
  gameCover: (id: string) => call<string | null>("game_cover", { id }),
  gameDetails: (id: string) => call<Details>("game_details", { id }),
  listSaves: () => call<SaveEntry[]>("list_saves"),
  storeItems: () => call<StoreItem[]>("store_items"),
  resolveDownload: (id: string) => call<Download>("resolve_download", { id }),
  storageUsage: () => call<Storage>("storage_usage"),
  storageFolders: () => call<Folder[]>("storage_folders"),
  setStorageFolder: (place: Place, path: string | null) => call<Folder[]>("set_storage_folder", { place, path }),
  installedApps: () => call<Installed[]>("installed_apps"),
  installApp: (id: string) => call<void>("install_app", { id }),
  uninstallApp: (id: string) => call<void>("uninstall_app", { id }),
  download: (id: string) => call<void>("download_game", { id }),
  cancelDownload: (id: string) => call<void>("cancel_download", { id }),
  deleteLocal: (id: string) => call<void>("delete_local", { id }),
  playOptions: (platform: string, title: string) => call<PlayOption[]>("play_options", { platform, title, sha1: null }),
  githubAccount: () => call<GithubAccount>("github_account"),
  githubSignInStart: () => call<DeviceCode>("github_sign_in_start"),
  githubSignInPoll: (deviceCode: string) => call<SignIn>("github_sign_in_poll", { deviceCode }),
  githubSignOut: () => call<void>("github_sign_out"),
  setFavourite: (id: string, favourite: boolean) => call<void>("set_favourite", { id, favourite }),
  vote: (platform: string, title: string, id: string, vote: Vote) => call<void>("vote", { platform, title, id, vote }),
};

/** Turns a cached file path from Rust into something an <img> can load. */
export function imageSrc(path: string | null): string | null {
  if (!path) return null;
  return inApp ? convertFileSrc(path) : path;
}

/** Opens a link in the system browser. */
export async function openUrl(url: string): Promise<void> {
  if (!inApp) {
    window.open(url, "_blank", "noopener");
    return;
  }
  const { openUrl } = await import("@tauri-apps/plugin-opener");
  await openUrl(url);
}

export async function pickFolder(title = "Choose your games folder"): Promise<string | null> {
  if (!inApp) return mock.pickFolder();
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}

export function onProgress(cb: (p: Progress) => void): () => void {
  if (!inApp) return mock.on("download-progress", cb);
  const un = listen<Progress>("download-progress", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}

export function onMoveProgress(cb: (p: MoveProgress) => void): () => void {
  if (!inApp) return mock.on("move-progress", cb);
  const un = listen<MoveProgress>("move-progress", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}

export function onFinished(cb: (f: Finished) => void): () => void {
  if (!inApp) return mock.on("download-finished", cb);
  const un = listen<Finished>("download-finished", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}
