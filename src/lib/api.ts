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
  download: (id: string) => call<void>("download_game", { id }),
  cancelDownload: (id: string) => call<void>("cancel_download", { id }),
  deleteLocal: (id: string) => call<void>("delete_local", { id }),
};

/** Turns a cached file path from Rust into something an <img> can load. */
export function imageSrc(path: string | null): string | null {
  if (!path) return null;
  return inApp ? convertFileSrc(path) : path;
}

export async function pickFolder(): Promise<string | null> {
  if (!inApp) return mock.pickFolder();
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: true, multiple: false, title: "Choose your games folder" });
  return typeof picked === "string" ? picked : null;
}

export function onProgress(cb: (p: Progress) => void): () => void {
  if (!inApp) return mock.on("download-progress", cb);
  const un = listen<Progress>("download-progress", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}

export function onFinished(cb: (f: Finished) => void): () => void {
  if (!inApp) return mock.on("download-finished", cb);
  const un = listen<Finished>("download-finished", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}
