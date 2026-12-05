// Thin layer over the Rust commands. Outside the app (a plain browser, the web preview)
// it falls back to a mock with sample data so the UI can be viewed anywhere.
import { invoke, convertFileSrc, addPluginListener } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as mock from "./mock";
import { initializePlatform, isAndroid, platformReady, type PlatformInfo } from "./platform.svelte";

export type SetupState = {
  source: "romm" | "local" | null;
  romm_url: string | null;
  username: string | null;
  local_path: string | null;
  download_dir: string;
  save_target: SaveTarget;
  saves_romm_url: string | null;
  saves_sync_supported: boolean;
  saves_sync_disabled_reason: string | null;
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
  /** Unix seconds of the last play, here or on any device RomM knows about. */
  last_played: number | null;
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

export type ConflictPolicy = "keep_newest" | "keep_local" | "keep_remote" | "ask";
/** How games open on a computer. */
export type WindowMode = "fullscreen" | "borderless" | "windowed";
export type SyncSettings = { conflict_policy: ConflictPolicy; backups_per_file: number };

export type SaveConflict = {
  game_id: string;
  game: string;
  file_name: string;
  device_modified: number;
  romm_modified: number;
};

export type SyncReport = {
  uploaded: string[];
  downloaded: string[];
  conflicts: SaveConflict[];
  errors: string[];
};

export type SaveBackup = {
  id: string;
  game_id: string;
  game: string;
  file_name: string;
  origin: "device" | "romm";
  created: number;
  size: number;
};

/** How a port was made: static recompilation, built from a decompilation, or a game-specific runtime. */
export type PortMethod = "recomp" | "decomp" | "runtime";

export type StoreItem = {
  id: string;
  name: string;
  kind: "port" | "emulator";
  method?: PortMethod | null;
  /** Ports: what the player supplies, e.g. "Your own US ROM". */
  requires?: string | null;
  /** Other names people search for it by. */
  aliases?: string[];
  description: string | null;
  homepage: string | null;
  systems: string[];
  games: { platform: string; title: string }[];
};

/** A picture for a ported game's Store tile: the game's own cover, or the port's icon. */
export type PortArt = { path: string; kind: "cover" | "logo" };
/** How a game is set up to play: its picked port or emulator, and whether that is here yet. */
export type GameSetup = { option: string; kind: "port" | "emulator"; installed: boolean };

export type SaveTarget = "folder" | "romm";
export type Place = "roms" | "saves" | "emulators" | "recomps" | "bios";
export type Folder = { place: Place; path: string; default_path: string; is_default: boolean; size: number };
export type FolderChange = { folders: Folder[]; kept: string[] };
export type MoveProgress = { place: Place; done: number; total: number };
export type Storage = { roms: number; apps: number; covers: number; free: number | null; total: number | null };
export type Installed = { id: string; version: string; file: string; path: string };
/** VirusTotal's result for a release file, from the catalog's scheduled check (docs/virustotal.md). */
export type Scan = {
  status: "clean" | "caution" | "flagged" | "pending" | "unknown";
  /** Engines calling it malicious. */
  flagged: number;
  engines: number;
  link: string | null;
};
export type Download = {
  version: string;
  file: string;
  url: string;
  size: number;
  digest: string | null;
  scan: Scan;
  /** Passed back to `installApp` to install a file VirusTotal flags anyway. */
  sha256: string | null;
};

export type Score = { average: number; votes: number };
export type PlayOption = {
  id: string;
  name: string;
  kind: "port" | "emulator";
  method?: PortMethod | null;
  score: Score;
  /** Ports: RecompHaven's quality tier, when it lists the port. */
  tier?: Tier | null;
  recommended: boolean;
  favourite: boolean;
  my_vote: Vote;
};
export type Vote = "up" | "down" | "none";
/** RecompHaven's quality tiers, best first. */
export type Tier = "S" | "A" | "B" | "C" | "D";
/** A ★ choice and when it was made (ms since 1970); the newest wins when syncing. */
export type Choice = { on: boolean; at: number };
export type GithubAccount = { voting_available: boolean; login: string | null };
export type DeviceCode = { device_code: string; user_code: string; verification_uri: string; interval: number; expires_in: number };
export type SignIn = { status: "pending"; interval: number | null } | { status: "done"; login: string };

export type GameStage = "preparing" | "syncing" | "running" | "finished" | "failed";
export type GameStatus = {
  id: string;
  stage: GameStage;
  with: string | null;
  message: string | null;
  minutes: number | null;
  missing_bios?: MissingBios | null;
  /** Setup-only progress should not occupy the active gameplay slot. */
  setup_only?: boolean;
};

export type BiosSource = "romm" | "folder";
export type BiosSetup = { source: BiosSource; folder: string; romm_available: boolean };
/** BIOS files an emulator needs that are neither in the BIOS folder nor on RomM. */
export type MissingBios = {
  emulator: string;
  system: string;
  missing: { name: string; files: string[]; hint: string | null }[];
  folder: string;
  /** RomM could have them but the sign-in can't read firmware: sign in again. */
  sign_in: boolean;
  message: string;
};

export type RaAccount = { user: string | null; emulators: boolean };
export type RaAchievement = {
  id: number;
  title: string;
  description: string;
  points: number;
  badge: string;
  /** ISO 8601 (UTC) when unlocked. */
  unlocked: string | null;
  hardcore: boolean;
};
export type RaProgress = {
  game_id: number;
  title: string;
  console: string;
  icon: string | null;
  url: string;
  total: number;
  earned: number;
  earned_hardcore: number;
  points: number;
  points_earned: number;
  award: string | null;
  achievements: RaAchievement[];
};
export type GameAchievements =
  | { status: "signed_out" | "unsupported" | "not_found" }
  | { status: "found"; matched_by: "romm" | "hash" | "title"; progress: RaProgress };
/** A bug report exactly as it would be sent, after secrets were removed. */
export type ReportPreview = { title: string; body: string; log_lines: number; login: string | null };
export type ReportSent = { number: number; url: string };
export type ReportFallback = { url: string; file: string };

export type ServerInfo = { url: string; version: string | null; insecure: boolean };
export type SourceInfo = {
  id: string;
  name: string;
  kind: "folder" | "romm";
  connected: boolean;
  error: string | null;
  path: string | null;
  url: string | null;
};
export type SourceFieldInfo = { id: string; label: string; kind: "text" | "password" | "directory"; required: boolean };
export type SourceTypeInfo = { id: string; label: string; fields: SourceFieldInfo[] };
export type AndroidTreeSelection = { kind: "saf-tree"; uri: string; label: string };
export type AndroidFileSelection = { kind: "saf-file"; uri: string; name: string; mimeType?: string | null; size?: number | null };
export type RomSelection = string | AndroidTreeSelection | AndroidFileSelection;
export type ImportSelection = { kind: "desktop-path"; path: string } | AndroidTreeSelection | AndroidFileSelection;
export type ImportCollisionPolicy = "skip" | "rename";
export type ImportProgress = {
  jobId: string;
  phase: "scanning" | "copying" | "finished" | "failed" | "cancelled";
  current: number;
  total: number;
  imported: number;
  skipped: number;
  error: string | null;
  bytesCopied?: number;
  bytesTotal?: number;
};
export type ArtworkSource = "local" | "romm" | "libretro";
export type ArtworkSettings = { order: ArtworkSource[]; online: boolean };
export type ArtworkOption = { source: ArtworkSource | "custom"; label: string; path: string | null; selected: boolean };
export type FolderScan = { platforms: number; games: number };
export type Step = "download" | "verify" | "extract" | "install";
export type JobStatus = "queued" | "running" | "paused" | "failed" | "done";
/** One item in the download queue (a game, recomp or emulator). */
export type DownloadJob = {
  id: string;
  title: string;
  subtitle: string;
  kind: "game" | "emulator" | "recomp";
  status: JobStatus;
  steps: Step[];
  step: Step;
  received: number;
  total: number;
  /** Bytes per second right now. */
  speed: number;
  /** Seconds left at the current speed. */
  eta: number | null;
  error: string | null;
  added: number;
  finished: number | null;
};
export type Progress = {
  id: string;
  received: number;
  total: number;
  speed?: number;
  eta?: number | null;
  step?: Step;
};
export type Finished = { id: string; error: string | null; cancelled: boolean };

export const inApp = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
export const platformInfo = () => call<PlatformInfo>("platform_info");
void initializePlatform(platformInfo);

const call = <T>(cmd: string, args?: Record<string, unknown>): Promise<T> =>
  inApp
    ? invoke<T>(cmd, args).catch((e) => {
        // Failed commands go in the log, so bug reports show what went wrong.
        if (cmd !== "log_from_ui") void invoke("log_from_ui", { level: "warn", message: `${cmd} failed: ${e}` }).catch(() => {});
        throw e;
      })
    : mock.call<T>(cmd, args);

export const api = {
  /** Copies ROM files or folders into Romora's imported games; progress comes as `rom-import-progress`. */
  importRoms: (items: RomSelection[], platform: string | null, collisionPolicy: ImportCollisionPolicy, jobId: string) => {
    const selections: ImportSelection[] = items.map((item) => (typeof item === "string" ? { kind: "desktop-path", path: item } : item));
    return call<void>("import_roms", { items: selections, platform, collisionPolicy, jobId });
  },
  cancelImport: (jobId: string) => call<void>("cancel_import", { jobId }),
  setupState: () => call<SetupState>("setup_state"),
  listSources: () => call<SourceInfo[]>("list_sources"),
  listSourceTypes: () => call<SourceTypeInfo[]>("list_source_types"),
  addSource: (typeId: string, values: Record<string, unknown>) => call<SourceInfo>("add_source", { typeId, values }),
  addFolderSource: (path: string, name: string | null = null) => call<SourceInfo>("add_folder_source", { path, name }),
  addRommSource: (name: string | null, url: string, username: string, password: string) =>
    call<SourceInfo>("add_romm_source", { name, url, username, password }),
  removeSource: (id: string) => call<void>("remove_source", { id }),
  artworkSettings: () => call<ArtworkSettings>("artwork_settings"),
  setArtworkSettings: (settings: ArtworkSettings) => call<void>("set_artwork_settings", { settings }),
  artworkOptions: (id: string) => call<ArtworkOption[]>("artwork_options", { id }),
  chooseArtwork: (id: string, source: string) => call<void>("choose_artwork", { id, source }),
  setCustomArtwork: (id: string, sourcePath: string) => call<void>("set_custom_artwork", { id, sourcePath }),
  clearCustomArtwork: (id: string) => call<void>("clear_custom_artwork", { id }),
  refreshArtwork: (id: string) => call<void>("refresh_artwork", { id }),
  rommProbe: (url: string) => call<ServerInfo>("romm_probe", { url }),
  rommLogin: (url: string, username: string, password: string) =>
    call<void>("romm_login", { url, username, password }),
  setLocalFolder: (path: string | AndroidTreeSelection) => call<FolderScan>("set_local_folder", { path }),
  resetSetup: () => call<void>("reset_setup"),
  listGames: (refresh = false) => call<Game[]>("list_games", { refresh }),
  gameCover: (id: string) => call<string | null>("game_cover", { id }),
  gameDetails: (id: string) => call<Details>("game_details", { id }),
  cachedGameDetails: (id: string) => call<Details | null>("cached_game_details", { id }),
  listSaves: () => call<SaveEntry[]>("list_saves"),
  syncGameSaves: (id: string) => call<SyncReport>("sync_game_saves", { id }),
  syncAllSaves: () => call<SyncReport>("sync_all_saves"),
  resolveSaveConflict: (id: string, fileName: string, keep: "device" | "romm") =>
    call<SyncReport>("resolve_save_conflict", { id, fileName, keep }),
  listSaveBackups: () => call<SaveBackup[]>("list_save_backups"),
  restoreSaveBackup: (id: string) => call<SyncReport>("restore_save_backup", { id }),
  syncSettings: () => call<SyncSettings>("sync_settings"),
  setConflictPolicy: (policy: ConflictPolicy) => call<void>("set_conflict_policy", { policy }),
  folderArtwork: () => call<boolean>("folder_artwork"),
  setFolderArtwork: (on: boolean) => call<void>("set_folder_artwork", { on }),
  windowMode: () => call<WindowMode>("window_mode"),
  setWindowMode: (mode: WindowMode) => call<void>("set_window_mode", { mode }),
  storeItems: () => call<StoreItem[]>("store_items"),
  resolveDownload: (id: string) => call<Download>("resolve_download", { id }),
  storageUsage: () => call<Storage>("storage_usage"),
  storageFolders: () => call<Folder[]>("storage_folders"),
  setStorageFolder: (place: Place, path: string | null, moveFiles: boolean) =>
    call<FolderChange>("set_storage_folder", { place, path, moveFiles }),
  rommLoginSaves: (url: string, username: string, password: string) =>
    call<void>("romm_login_saves", { url, username, password }),
  setSaveTarget: (target: SaveTarget) => call<void>("set_save_target", { target }),
  installedApps: () => call<Installed[]>("installed_apps"),
  /** `accepted`: SHA-256 of a VirusTotal-flagged file the player chose to install anyway. */
  installApp: (id: string, accepted: string | null = null) => call<void>("install_app", { id, accepted }),
  listDownloads: () => call<DownloadJob[]>("list_downloads"),
  pauseDownload: (id: string) => call<void>("pause_download", { id }),
  resumeDownload: (id: string) => call<void>("resume_download", { id }),
  pauseAllDownloads: () => call<void>("pause_all_downloads"),
  resumeAllDownloads: () => call<void>("resume_all_downloads"),
  clearFinishedDownloads: () => call<void>("clear_finished_downloads"),
  uninstallApp: (id: string) => call<void>("uninstall_app", { id }),
  download: (id: string) => call<void>("download_game", { id }),
  cancelDownload: (id: string) => call<void>("cancel_download", { id }),
  deleteLocal: (id: string) => call<void>("delete_local", { id }),
  playOptions: (platform: string, title: string) => call<PlayOption[]>("play_options", { platform, title, sha1: null }),
  githubAccount: () => call<GithubAccount>("github_account"),
  githubSignInStart: () => call<DeviceCode>("github_sign_in_start"),
  githubSignInPoll: (deviceCode: string) => call<SignIn>("github_sign_in_poll", { deviceCode }),
  githubSignOut: () => call<void>("github_sign_out"),
  settingsSyncPull: () => call<string | null>("settings_sync_pull"),
  settingsSyncPush: (content: string) => call<void>("settings_sync_push", { content }),
  setFavourite: (id: string, favourite: boolean) => call<void>("set_favourite", { id, favourite }),
  /** Resolves to true when GitHub has the vote now, false when it is kept on this device for later. */
  vote: (platform: string, title: string, id: string, vote: Vote) => call<boolean>("vote", { platform, title, id, vote }),
  favouriteChoices: () => call<Record<string, Choice>>("favourite_choices"),
  mergeFavouriteChoices: (choices: Record<string, Choice>) =>
    call<Record<string, Choice>>("merge_favourite_choices", { choices }),
  uploadVotes: () => call<number>("upload_votes"),
  /** Plays a game with the chosen (or best) way to play; progress comes as `game-status`. */
  playGame: (id: string, option: string | null = null, pad: string | null = null) => call<void>("play_game", { id, option, pad }),
  /** Remembers the way to play, then downloads the ROM and installs it in the background. */
  prepareGame: (id: string, option: string | null) => call<void>("prepare_game", { id, option }),
  gameChoice: (id: string) => call<string | null>("game_choice", { id }),
  gameSetups: () => call<Record<string, GameSetup>>("game_setups"),
  portArt: (platform: string, title: string) => call<PortArt | null>("port_art", { platform, title }),
  setGameChoice: (id: string, option: string) => call<void>("set_game_choice", { id, option }),
  runningGame: () => call<string | null>("running_game"),
  raAccount: () => call<RaAccount>("ra_account"),
  /** The password, when given, is used once to sign emulators in and is not kept. */
  raSignIn: (user: string, apiKey: string, password: string | null) =>
    call<RaAccount>("ra_sign_in", { user, apiKey, password }),
  raSignOut: () => call<void>("ra_sign_out"),
  raGameProgress: (id: string, refresh = false) => call<GameAchievements>("ra_game_progress", { id, refresh }),
  /** Opens (creating) the BIOS folder for a console. */
  openBiosFolder: (system: string) => call<void>("open_bios_folder", { system }),
  biosSetup: () => call<BiosSetup>("bios_setup"),
  setBiosSource: (source: BiosSource) => call<void>("set_bios_source", { source }),
  /** Gets BIOS files and writes the emulator's settings without starting the game. */
  setupGame: (id: string, option: string | null) => call<MissingBios | null>("setup_game", { id, option }),
  nativeSetup: (id: string, pad: string | null) => call<void>("native_setup", { id, pad }),
  nativeSetupAvailable: (id: string) => call<boolean>("native_setup_available", { id }),
  rommSignInAgain: (password: string) => call<void>("romm_sign_in_again", { password }),
  /** Adds a line to Romora's log file. */
  log: (level: "info" | "warn" | "error", message: string) => call<void>("log_from_ui", { level, message }),
  bugReportPreview: (title: string, description: string, steps: string, includeLogs: boolean) =>
    call<ReportPreview>("bug_report_preview", { title, description, steps, includeLogs }),
  /** Files the previewed report as a GitHub issue with the signed-in account. */
  bugReportSend: (title: string, body: string) => call<ReportSent>("bug_report_send", { title, body }),
  /** Saves the report to a file and returns a filled-in GitHub new-issue link. */
  bugReportFallback: (title: string, body: string) => call<ReportFallback>("bug_report_fallback", { title, body }),
  openBugReportFolder: () => call<void>("open_bug_report_folder"),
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

/** Picks a storage path that can be moved by filesystem commands. Android SAF URIs are not paths. */
export async function pickFolder(title = "Choose a folder"): Promise<string | null> {
  await platformReady();
  if (!inApp) return mock.pickFolder();
  if (isAndroid() || !((await platformInfoCached()).capabilities.storage_folder_selection)) throw new Error("Choosing storage folders is unavailable on this device.");
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}

/** Picks a game library folder; Android returns a SAF selection that is handled by its storage bridge. */
export async function pickLibraryFolder(title = "Choose your games folder"): Promise<string | AndroidTreeSelection | null> {
  await platformReady();
  if (!inApp) return mock.pickFolder();
  if (isAndroid()) return call<AndroidTreeSelection | null>("android_pick_tree");
  if (!((await platformInfoCached()).capabilities.library_folder_selection)) throw new Error("Choosing a library folder is unavailable on this device.");
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}

async function platformInfoCached(): Promise<PlatformInfo> {
  const { platform } = await import("./platform.svelte");
  return platform.info;
}


export async function pickRomFiles(): Promise<RomSelection[]> {
  await platformReady();
  if (!inApp) return mock.pickRomFiles();
  if (isAndroid()) return call<AndroidFileSelection[]>("android_pick_files");
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: false, multiple: true, title: "Choose ROM files" });
  return Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
}

export async function pickImageFile(): Promise<string | null> {
  await platformReady();
  if (!inApp) return mock.pickImageFile();
  if (isAndroid()) {
    const selected = await call<AndroidFileSelection | null>("android_pick_image");
    if (!selected) return null;
    const supported = new Set(["image/png", "image/jpeg", "image/webp"]);
    const extension = selected.name.split(".").at(-1)?.toLowerCase();
    if (selected.mimeType ? !supported.has(selected.mimeType.toLowerCase()) : !["png", "jpg", "jpeg", "webp"].includes(extension ?? "")) {
      throw new Error("Choose a PNG, JPEG or WebP image.");
    }
    if (selected.size != null && selected.size > 8 * 1024 * 1024) throw new Error("Artwork must be smaller than 8 MB.");
    return selected.uri;
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: false, multiple: false, title: "Choose artwork", filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] }] });
  return typeof picked === "string" ? picked : null;
}

export function onRomImportProgress(cb: (progress: ImportProgress) => void): () => void {
  if (!inApp) return mock.on("rom-import-progress", cb);
  const un = listen<ImportProgress>("rom-import-progress", (e) => cb(e.payload));
  const nativeUn = isAndroid()
    ? addPluginListener<{ jobId: string; received: number; total: number }>("android-storage", "copy-progress", (p) =>
        cb({ jobId: p.jobId, phase: "copying", current: 0, total: 0, imported: 0, skipped: 0, error: null, bytesCopied: p.received, bytesTotal: p.total }),
      )
    : null;
  return () => {
    void un.then((f) => f());
    if (nativeUn) void nativeUn.then((l) => l.unregister());
  };
}

export function onProgress(cb: (p: Progress) => void): () => void {
  if (!inApp) return mock.on("download-progress", cb);
  const un = listen<Progress>("download-progress", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}

/** The RomM game list changed after the app showed the one saved last time. */
export function onGamesChanged(cb: () => void): () => void {
  if (!inApp) return () => {};
  const un = listen("games-changed", () => cb());
  return () => void un.then((f) => f());
}

export function onDownloadsChanged(cb: (jobs: DownloadJob[]) => void): () => void {
  if (!inApp) return mock.on("downloads-changed", cb);
  const un = listen<DownloadJob[]>("downloads-changed", (e) => cb(e.payload));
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

/** Fires after every save sync, including the automatic one when a game closes. */
export function onSavesSynced(cb: (r: SyncReport) => void): () => void {
  if (!inApp) return mock.on("saves-synced", cb);
  const un = listen<SyncReport>("saves-synced", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}

/** Where a game is on its way to being played, and when it closes. */
export function onGameStatus(cb: (s: GameStatus) => void): () => void {
  if (!inApp) return mock.on("game-status", cb);
  const un = listen<GameStatus>("game-status", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}
