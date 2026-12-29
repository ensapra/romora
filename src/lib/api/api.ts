// Thin layer over the Rust commands. Outside the app (a plain browser, the web preview)
// it falls back to a mock with sample data so the UI can be viewed anywhere.
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as mock from "./mock";
import { consoleName } from "$lib/utils/consoles";
import type { PlatformInfo } from "$lib/platform/platform.svelte";
import { pickAddon, pickSave, pickLibraryFolder as platformPickLibraryFolder, pickStorageFolder } from "$lib/platform/pickers";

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
  /** IGDB game id, when RomM matched the game: finds its ports whatever the title says. */
  igdb?: number | null;
  platform_name: string;
  size: number;
  cover: string | null;
  has_cover: boolean;
  downloaded: boolean;
  deletable: boolean;
  /** Unix seconds of the last play, here or on any device RomM knows about. */
  last_played: number | null;
  /** Only a save is known for this game: its ROM is not in the library. It shows in the library
   * marked as a save, with its saves and backups in its info. */
  save_only?: boolean;
};

/** A game a port plays, as its Addon names it: the console it is for, its title, and its IGDB
 * id when the source gives one. A remake or another console's version is another game. */
export type GameRef = { platform: string; title: string; aka?: string[]; igdb?: number | null; id?: string | null; cover?: string | null };

export type Details = {
  summary: string | null;
  rating: number | null;
  release_year: number | null;
  last_played: string | null;
  minutes_played: number | null;
  latest_save: string | null;
  latest_save_name: string | null;
  /** Pictures of the game being played: https addresses, or paths on the RomM server to fetch
   * with `gamePicture`. */
  screenshots: string[];
};

export type SaveEntry = {
  game_id: string;
  game: string;
  platform: string;
  file_name: string;
  emulator: string | null;
  size: number;
  updated_at: string;
  /** The copy sync plays with: the newest of the game's copies in different emulator formats. */
  in_use: boolean;
  /** How many copies of this save the game has in different emulator formats. */
  choices: number;
  /** When the save was made (Unix seconds); picking it again keeps this time. One game's files only. */
  saved_at?: number;
  /** The save's sha1. One game's files only. */
  content?: string;
};

/** How games open on a computer. */
export type WindowMode = "fullscreen" | "borderless" | "windowed";
export type SyncSettings = { backups_per_file: number; save_conversion: SaveChoice };
/** What to do when a save has to be converted for another emulator. */
export type SaveChoice = "ask" | "new_save" | "replace" | "keep";
/** The save Romora would convert before Play. */
export type SaveConversionPlan = { from_file: string; to_file: string; converts: boolean; emulator: string };

export type SaveConflict = {
  game_id: string;
  game: string;
  file_name: string;
  device_modified: number;
  romm_modified: number;
};

/** One playthrough of a game: a RomM channel with its own saves and versions. */
export type ChannelSave = { id: number; file_name: string; size: number; updated_at: string; current: boolean };
export type Playthrough = { id: string; label: string; saved_at: number | null; versions: number; active: boolean; saves: ChannelSave[]; /** Why its history on RomM couldn't be read. */ problem?: string | null };

/** The player's answer about one save: this device's copy, RomM's, or kept on this device only. */
export type SaveKeep = "device" | "romm" | "here";

/** What the player has to decide about a game's saves. Nothing to decide when `unreachable` is
 * null and both lists are empty. */
export type SaveQuestion = {
  game_id: string;
  when: "before_play" | "after_play";
  /** Why the saves could not sync with RomM. */
  unreachable: string | null;
  /** Signing in to RomM again fixes it. */
  sign_in: boolean;
  /** This device has a save for the game. */
  has_save: boolean;
  conflicts: SaveConflict[];
  gone_from_romm: SaveConflict[];
  /** Saves on this device the game wouldn't start with unless the player says so. */
  unused?: UnusedSaves | null;
  /** The port or emulator about to start. */
  program?: string;
};

export type UnusedSaves = {
  /** Newest first. `fits`: whether the program can use it, as far as its contents tell. */
  files: { file_name: string; saved_at: number; fits: "yes" | "unsure" | "no" }[];
  /** When the progress the program has now was saved (Unix seconds); null: it has none. */
  current_at: number | null;
};

export type SyncReport = {
  uploaded: string[];
  downloaded: string[];
  conflicts: SaveConflict[];
  /** Saves RomM had at the last sync and no longer has: the player decides. Optional so older
   * reports still type-check. */
  gone_from_romm?: SaveConflict[];
  errors: string[];
  /** Older copies of a game's save in another emulator's format, moved to the backups so each
   * game keeps one save. Optional so older reports still type-check. */
  superseded?: string[];
  /** Games with a newer save on RomM that this device hasn't downloaded yet. Optional: only the
   * preview sends it so far. */
  not_downloaded?: { game_id: string }[];
};

export type SaveBackup = {
  id: string;
  game_id: string;
  game: string;
  file_name: string;
  origin: "device" | "romm";
  created: number;
  size: number;
  /** When the save in it was made (Unix seconds). One game's backups only. */
  saved_at?: number;
  /** The save's sha1, so a backup of the save in use is shown once. One game's backups only. */
  content?: string;
};

/** How a port was made: static recompilation, built from a decompilation, or a game-specific runtime. */
export type PortMethod = "recomp" | "decomp" | "runtime";

/** What Romora can do with an entry on this device: never more than its Addons give it. */
export type Support = {
  install: boolean;
  /** `direct`: Play starts the game; `program`: Play opens the program, where the player picks the game. */
  launch: "direct" | "program" | "no";
  /** Romora sets it up (settings, BIOS, inputs) before a game. */
  configure: boolean;
  /** Its in-game saves sync with RomM. */
  saves: boolean;
  /** Why something above is missing, in plain words. */
  notes: string[];
};
/** One Addon listing a project, with what Romora could do through it. */
export type SourceRef = { addon: string; addon_name: string; source_id: string; support: Support; page?: string | null };
/** A rating from the source's own players (0 to 5), not Romora's. */
export type Rating = { score: number; count?: number };
export type Pictures = { icon?: string | null; cover?: string | null; hero?: string | null; logo?: string | null; screenshots?: string[] };

export type StoreItem = {
  /** Romora's id for the project, from its repository: `owner--repo`. */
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
  games: GameRef[];
  /** Its app icon (https), from its Addon. */
  art?: string | null;
  /** More places to look for its app icon when `art` is missing or fails (the App icons Addon). */
  icons?: string[];
  /** A wide picture of it from its source (https), shown before any guessed title screen. */
  banner?: string | null;
  /** Every picture its Addons give. */
  pictures?: Pictures;
  source?: { repo: string; forge?: string | null; gitlab?: boolean };
  /** The Addon in use for it, and every Addon listing it (the one in use first). */
  addon?: string;
  sources?: SourceRef[];
  support?: Support;
  /** Steps the player does by hand after installing, from its source. */
  manual_steps?: string[];
  /** When its source first listed it (ISO date), for the Store's "New" picks. */
  added?: string | null;
  /** How many players its source counts, for the Store's "Trending" picks and popular row. */
  popularity?: number | null;
  rating?: Rating | null;
  /** How much of it its source says was made with AI: `generated` (mostly) or `assisted`. */
  ai?: "generated" | "assisted" | null;
  /** Why it is no longer updated (its source says the project ended or is archived). */
  ended?: string | null;
  /** Players' reports on its source: how many say it doesn't work, and how many hit problems. */
  reports?: { broken: number; issues: number } | null;
};

/** An Addon: a source of ports and emulators, in its own folder (docs/addons.md). */
export type AddonCapability = "catalog" | "releases" | "profiles" | "covers" | "icons" | "wallpapers";
export type AddonReport = {
  entries: number;
  /** Entries it listed that Romora couldn't use, and why for the first few. */
  skipped: number;
  problems: string[];
  /** Unix seconds of the last successful refresh. */
  refreshed_at: number | null;
  /** The last refresh used the copy on this device because the source couldn't be reached. */
  offline: boolean;
  error: string | null;
};
/** Kinds of thing asked for in an order (first wins): ports and emulators from Addons, games
 * from the library's sources, BIOS from RomM or the BIOS folder, covers from
 * RomM or the covers Addons. */
export type AddonKind = "ports" | "emulators" | "roms" | "bios" | "artwork" | "covers" | "icons" | "wallpapers";
/** One Addon or source in such an order. */
export type OrderItem = { id: string; name: string };
/** A setting an Addon asks for. Secrets are kept in the system keychain and never sent back:
 * `set` says one is kept. */
export type AddonField = { id: string; label: string; kind: "text" | "url" | "secret"; value: string; set: boolean; required: boolean };
export type AddonView = {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  homepage: string | null;
  license: string | null;
  capabilities: AddonCapability[];
  hosts: string[];
  enabled: boolean;
  /** Came with Romora. */
  default: boolean;
  origin: string;
  report: AddonReport;
  /** Why it can't load, if it can't. */
  problem: string | null;
  /** Why its last automatic update failed; the version in use stays. */
  update_error: string | null;
  refresh_hours: number | null;
  /** What it gives. */
  provides: AddonKind[];
  /** Its own settings, on its page in Settings. */
  fields: AddonField[];
};
/** A game to find pictures for, through the covers Addons: its console, dump names to try
 * (best first) or only its title, and whether the box or a wide title screen is wanted. */
export type WallpaperQuery = { console: string; title: string; igdb?: number | null };
export type CoverQuery = { console: string; names?: string[]; title?: string | null; kind?: "boxart" | "title" | "snap" };
export type AddonPreview = {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  capabilities: AddonCapability[];
  hosts: string[];
  compatible: { Ok: null } | { Err: string };
  /** Replaces an installed Addon of that version. */
  replaces: string | null;
};
export type AddonListing = { id: string; name: string; description: string; version: string; from: string; capabilities: AddonCapability[]; lists: boolean; problem: string | null };

/** One release of a port or emulator, for its versions list. Several can be installed side by side. */
export type AppVersion = {
  version: string;
  channel: "stable" | "prerelease" | "nightly";
  /** Unix seconds. */
  published: number | null;
  /** Bytes of this device's file. */
  size: number | null;
  installed: boolean;
  /** The one Play starts. */
  current: boolean;
};
/** A newer release in the channel an install follows. */
export type AppUpdate = { id: string; current: string; latest: string; channel: AppVersion["channel"]; /** The player turned it down: only installed when they ask. */ declined: boolean };

/** A picture for a ported game's Store tile: the game's own cover, or the port's icon. */
export type PortArt = { path: string; kind: "cover" | "logo" };
/** How a game is set up to play: its picked port or emulator, and whether that is here yet. */
/** How asking to uninstall went. `would_lose`: still installed, because saves in it can't be brought
 * back first and would be deleted with it; only `anyway` goes on. */
export type Uninstalled = { state: "gone" } | { state: "kept" } | { state: "would_lose"; why: string };
/** `would_lose`: its port or emulator is still here for that reason. */
export type RemovedGame = { rom: boolean; app: string | null; would_lose: { app: string; why: string } | null };
export type GameSetup = { option: string; kind: "port" | "emulator"; installed: boolean };

export type SaveTarget = "folder" | "romm";
export type Place = "roms" | "saves" | "emulators" | "recomps" | "bios" | "shortcuts";
/** What making shortcuts did: the folder, how many were written, and files left alone because Romora didn't write them. */
export type ShortcutReport = { folder: string; written: number; kept: string[] };
export type Folder = { place: Place; path: string; default_path: string; is_default: boolean; size: number };
export type FolderChange = { folders: Folder[]; kept: string[] };
export type MoveProgress = { place: Place; done: number; total: number };
export type Storage = { roms: number; apps: number; saves: number; covers: number; free: number | null; total: number | null };
export type Installed = {
  id: string;
  version: string;
  file: string;
  path: string;
  package?: string;
  /** The Addon it came from, and the release channel it follows. */
  addon?: string;
  channel?: AppVersion["channel"];
  /** A copy the player installed themselves: `path` is their folder, which Romora never changes. */
  linked?: boolean;
  /** Android: the installed app's own icon, as a PNG data URL. */
  icon?: string;
};
export type Download = {
  version: string;
  file: string;
  url: string;
  size: number;
  digest: string | null;
};

/** Whether a game's current save works with a way to play. */
export type SaveCompat = "works" | "converts" | "new" | "unknown";
export type SaveCompatReport = {
  /** The game's current save file, if it has one. */
  file: string | null;
  /** By way-to-play id. */
  options: Record<string, SaveCompat>;
};

export type PlayOption = {
  id: string;
  name: string;
  kind: "port" | "emulator";
  method?: PortMethod | null;
  /** Its source's own rating, when it has one. */
  rating?: Rating | null;
  /** Ports: RecompHaven's quality tier, when known. */
  tier?: Tier | null;
  recommended: boolean;
  favourite: boolean;
  /** Whether its in-game saves sync with RomM on this device. Ports decide it with their
   * setup profile once installed (`from_profile`). */
  saves?: SaveSupport;
  support?: Support;
  /** Name of the Addon it installs from. */
  addon?: string;
};
export type SaveSupport =
  | { state: "synced" }
  | { state: "no_saves" }
  | { state: "from_profile" }
  | { state: "not_synced"; reason: string };
/** RecompHaven's quality tiers, best first. */
export type Tier = "S" | "A" | "B" | "C" | "D";
/** A ★ choice and when it was made (ms since 1970); the newest wins when syncing. */
export type Choice = { on: boolean; at: number };
export type GithubAccount = { sign_in_available: boolean; login: string | null };
export type DeviceCode = { device_code: string; user_code: string; verification_uri: string; interval: number; expires_in: number };
export type SignIn = { status: "pending"; interval: number | null } | { status: "done"; login: string };

export type GameStage = "preparing" | "syncing" | "running" | "finished" | "returned_to_app" | "failed" | "saves_synced" | "saves_not_synced";
/** What the small play window shows (play_window.rs). */
export type PlayWindowState = { game: string; name: string; status: GameStatus | null };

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

/** Settings › Downloads. */
export type DownloadSettings = { max_downloads: number; max_speed_mbps: number; auto_update_apps: boolean };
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
export type AndroidTreeSelection = { kind: "saf-tree"; uri: string; label: string };
export type ArtSize = "small" | "large";
export type FolderScan = { platforms: number; games: number };
/** `upload` is a save going to RomM; a save coming from RomM uses `download`. */
export type Step = "download" | "verify" | "extract" | "install" | "upload";
export type JobStatus = "queued" | "running" | "paused" | "failed" | "done";
/** One item in the download queue (a game, recomp or emulator). */
export type DownloadJob = {
  id: string;
  title: string;
  subtitle: string;
  /** `save`: a game's save going to or coming from RomM. Its id is `save:<game id>/<file name>`. */
  kind: "game" | "emulator" | "recomp" | "save";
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

/** Android: the newest release with an APK (betas too with `prerelease`) when it is newer than this app. */
export const checkApkUpdate = (prerelease = false) => call<{ version: string; notes: string } | null>("check_apk_update", { prerelease });
/** Android: Romora downloads its newest APK (checksum and signature checked) and returns its version. */
export const downloadApkUpdate = (prerelease = false) => call<string>("download_apk_update", { prerelease });
/** Desktop: the newer release the updater would install (betas too with `prerelease`), as the
 *  updater plugin's `Update` metadata, or null when up to date. */
export type DesktopUpdateMetadata = { rid: number; currentVersion: string; version: string; date?: string; body?: string; rawJson: Record<string, unknown> };
export const checkAppUpdate = (prerelease = false) => call<DesktopUpdateMetadata | null>("check_app_update", { prerelease });
/** Android: opens the system install screen for an update `downloadApkUpdate` fetched. */
export const installApkUpdate = (version: string) => call<void>("install_apk_update", { version });
export type ApkUpdateProgress = { received: number; total: number | null };
export function onApkUpdateProgress(cb: (p: ApkUpdateProgress) => void): () => void {
  if (!inApp) return () => {};
  const un = listen<ApkUpdateProgress>("apk-update-progress", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}

/** CSS pixels the status bar, cutout and navigation bar cover on each side (Android). */
export type SystemInsets = { top: number; right: number; bottom: number; left: number };

/** A handheld's screen with the game art: Android's main one (the AYN Thor's top), the second, or
 * neither: then Romora uses one screen. */
export type ArtScreen = "main" | "second" | "off";
export type SecondScreen = { available: boolean; art_on: ArtScreen };
/** The page's width in pixels and its screen's density; zero where the page needs no help. */
export type ScreenFit = { width: number; density: number };
/** The game to show there; the pictures are web addresses. */
export type GameArt = { id: string; title: string; line: string; wallpaper: string | null; cover: string | null };

const call = <T>(cmd: string, args?: Record<string, unknown>): Promise<T> =>
  inApp
    ? invoke<T>(cmd, args).catch((e) => {
        // Failed commands go in the log, so bug reports show what went wrong.
        if (cmd !== "log_from_ui") void invoke("log_from_ui", { level: "warn", message: `${cmd} failed: ${e}` }).catch(() => {});
        throw e;
      })
    : mock.call<T>(cmd, args);

export const api = {
  setupState: () => call<SetupState>("setup_state"),
  /** Empties the artwork cache (player-picked covers stay) and returns the bytes freed. */
  clearArtworkCache: () => call<number>("clear_artwork_cache"),
  rommProbe: (url: string) => call<ServerInfo>("romm_probe", { url }),
  rommLogin: (url: string, username: string, password: string) =>
    call<void>("romm_login", { url, username, password }),
  setLocalFolder: (path: string | AndroidTreeSelection) => call<FolderScan>("set_local_folder", { path }),
  /** Games with the same console names the Store shows (see `consoleName`). */
  listGames: async (refresh = false) =>
    (await call<Game[]>("list_games", { refresh })).map((g) => ({ ...g, platform_name: consoleName(g.platform, g.platform_name) })),
  /** A game's cached cover. `small` for cards and lists, `large` for the info panel. */
  gameCover: (id: string, size: ArtSize = "small") => call<string | null>("game_cover", { id, size }),
  gameDetails: (id: string) => call<Details>("game_details", { id }),
  cachedGameDetails: (id: string) => call<Details | null>("cached_game_details", { id }),
  /** One of `Details.screenshots` kept on the game's server, as a `data:` address (never stored). */
  gamePicture: (id: string, path: string) => call<string | null>("game_picture", { id, path }),
  listSaves: (id?: string) => call<SaveEntry[]>("list_saves", { id }),
  /** The port or emulator each save file belongs to (file name -> its name), where it can be told. */
  savePrograms: (id: string, files: string[]) => call<Record<string, string>>("save_programs", { id, files }),
  syncGameSaves: (id: string) => call<SyncReport>("sync_game_saves", { id }),
  /** A game's playthroughs (RomM channels), or null when its saves can't use them. */
  playthroughs: (id: string) => call<Playthrough[] | null>("playthroughs", { id }),
  usePlaythrough: (id: string, channel: string) => call<SyncReport>("use_playthrough", { id, channel }),
  newPlaythrough: (id: string, label: string) => call<SyncReport>("new_playthrough", { id, label }),
  /** Syncs a game's saves before Play (or again after an answer) and returns what the player
   * has to decide, if anything. */
  checkSaves: (id: string) => call<SaveQuestion>("check_saves", { id }),
  /** A game's info is open: brings a save uploaded elsewhere down (it becomes the one in use).
   * Nothing while the game is open. */
  refreshSaves: (id: string) => call<SyncReport>("refresh_saves", { id }),
  resolveSaveConflict: (id: string, fileName: string, keep: SaveKeep) =>
    call<SyncReport>("resolve_save_conflict", { id, fileName, keep }),
  listSaveBackups: (id?: string) => call<SaveBackup[]>("list_save_backups", { id }),
  restoreSaveBackup: (id: string, gameId?: string) => call<SyncReport>("restore_save_backup", { id, gameId }),
  /** Makes a save file the game's current save; what was there goes to the backups first. */
  importSave: (id: string, path: string) => call<SyncReport>("import_save", { id, path }),
  useSave: (id: string, fileName: string) => call<SyncReport>("use_save", { id, fileName }),
  /** Answers `SaveQuestion.unused`: play with `keep`, or null for the progress there is. */
  settleUnusedSaves: (id: string, keep: string | null, files: string[]) => call<SyncReport>("settle_unused_saves", { id, keep, files }),
  syncSettings: () => call<SyncSettings>("sync_settings"),
  /** How many save backups this device keeps (and their size); with `remove`, deletes them all. */
  clearSaveBackups: (remove: boolean) => call<{ files: number; bytes: number }>("clear_save_backups", { delete: remove }),
  setBackupsPerSave: (count: number) => call<void>("set_backups_per_save", { count }),
  setSaveConversion: (choice: SaveChoice) => call<void>("set_save_conversion", { choice }),
  saveConversion: (id: string, option: string | null = null, synced = false) => call<SaveConversionPlan | null>("save_conversion", { id, option, synced }),
  windowMode: () => call<WindowMode>("window_mode"),
  systemInsets: () => call<SystemInsets>("system_insets"),
  secondScreen: () => call<SecondScreen>("second_screen"),
  screenFit: () => call<ScreenFit>("screen_fit"),
  setArtScreen: (screen: ArtScreen) => call<void>("set_art_screen", { screen }),
  showGameArt: (art: GameArt) => call<void>("show_game_art", { art }),
  /** Brings the art back over a game the player is done with. */
  raiseGameArt: () => call<void>("raise_game_art"),
  /** Nothing covers the art any more: the game closed. */
  gameArtBack: () => call<void>("game_art_back"),
  setWindowMode: (mode: WindowMode) => call<void>("set_window_mode", { mode }),
  storeItems: () => call<StoreItem[]>("store_items"),
  /** Display names of every console Romora knows, by RomM slug. */
  consoleNames: () => call<Record<string, string>>("console_names"),
  resolveDownload: (id: string) => call<Download>("resolve_download", { id }),
  addons: () => call<AddonView[]>("addons_list"),
  setAddonEnabled: (id: string, on: boolean) => call<AddonView[]>("addon_set_enabled", { id, on }),
  /** The order Addons are asked for one kind (first wins), only the ones switched on. */
  /** Connects with an Addon's settings (e.g. a RomM server address and account) and says if it worked. */
  checkAddon: (id: string) => call<{ ok: boolean; message: string }>("addon_check", { id }),
  addonOrder: (kind: AddonKind) => call<OrderItem[]>("addon_order", { kind }),
  moveAddonIn: (kind: AddonKind, id: string, up: boolean) => call<OrderItem[]>("addon_order_move", { kind, id, up }),
  /** `from`: a repository (`owner/repo` or its URL), an addon.json URL, or a file or folder on this device. */
  previewAddon: (from: string) => call<AddonPreview>("addon_preview", { from }),
  installAddon: (from: string) => call<AddonView>("addon_install", { from }),
  removeAddon: (id: string) => call<AddonView[]>("addon_remove", { id }),
  /** For each query, picture addresses to try, best first (empty with no covers Addon on). */
  addonWallpapers: (query: WallpaperQuery) => call<string[]>("addon_wallpapers", { query }),
  addonCovers: (queries: CoverQuery[]) => call<string[][]>("addon_covers", { queries }),
  addonDirectory: () => call<AddonListing[]>("addon_directory"),
  setAddonField: (id: string, field: string, value: string) => call<AddonView>("addon_set_field", { id, field, value }),
  appVersions: (id: string) => call<AppVersion[]>("app_versions", { id }),
  appSupport: (id: string) => call<Support>("app_support", { id }),
  installAppVersion: (id: string, version: string) => call<void>("install_app_version", { id, version }),
  useAppVersion: (id: string, version: string) => call<void>("use_app_version", { id, version }),
  removeAppVersion: (id: string, version: string) => call<void>("remove_app_version", { id, version }),
  appUpdates: () => call<AppUpdate[]>("app_updates"),
  prereleases: () => call<boolean>("prereleases"),
  setPrereleases: (on: boolean) => call<void>("set_prereleases", { on }),
  /** Android: whether apps are installed with Romora's save bridge (`available`: this device can). */
  appPatching: () => call<{ available: boolean; on: boolean }>("app_patching"),
  setAppPatching: (on: boolean) => call<void>("set_app_patching", { on }),
  /** Android: whether Romora looks for new saves now and then without being open. */
  backgroundSaves: () => call<{ available: boolean; on: boolean; instant: boolean }>("background_saves"),
  setBackgroundSaves: (on: boolean) => call<void>("set_background_saves", { on }),
  /** Android: as soon as a game closes; turning it on may open the "Usage access" settings. */
  setInstantSaves: (on: boolean) => call<void>("set_instant_saves", { on }),
  /** Android: whether the installed copy came from elsewhere, so Romora can't install over it. */
  needsReinstall: (id: string) => call<boolean>("needs_reinstall", { id }),
  /** Opens Android's uninstall screen for that copy. `anyway`: see `uninstallApp`. */
  uninstallForReinstall: (id: string, anyway = false) => call<Uninstalled>("uninstall_for_reinstall", { id, anyway }),
  /** What the app container of the 0.1.2 betas left behind; size 0 when there is nothing. */
  oldContainer: () => call<{ size: number; not_copied: number }>("old_container"),
  clearOldContainer: () => call<void>("clear_old_container"),
  storageUsage: () => call<Storage>("storage_usage"),
  storageFolders: () => call<Folder[]>("storage_folders"),
  setStorageFolder: (place: Place, path: string | null, moveFiles: boolean) =>
    call<FolderChange>("set_storage_folder", { place, path, moveFiles }),
  setSaveTarget: (target: SaveTarget) => call<void>("set_save_target", { target }),
  installedApps: () => call<Installed[]>("installed_apps"),
  /** Android: icons read from downloaded APKs whose app isn't installed, by catalog id. */
  downloadedAppIcons: () => call<Record<string, string>>("downloaded_app_icons"),
  /** Queues the install; an app installed from its store page answers with that page instead. */
  installApp: (id: string) => call<string | null>("install_app", { id }),
  listDownloads: () => call<DownloadJob[]>("list_downloads"),
  pauseDownload: (id: string) => call<void>("pause_download", { id }),
  resumeDownload: (id: string) => call<void>("resume_download", { id }),
  pauseAllDownloads: () => call<void>("pause_all_downloads"),
  resumeAllDownloads: () => call<void>("resume_all_downloads"),
  clearFinishedDownloads: () => call<void>("clear_finished_downloads"),
  /** `anyway`: the player was told which saves go with it (`would_lose`) and still wants it gone. */
  uninstallApp: (id: string, anyway = false) => call<Uninstalled>("uninstall_app", { id, anyway }),
  /** Uses a copy the player installed themselves in `folder`, without moving or changing it. */
  linkApp: (id: string, folder: string) => call<void>("link_app", { id, folder }),
  cancelDownload: (id: string) => call<void>("cancel_download", { id }),
  /** Removes the game's port, or its emulator if no other game uses it, and its downloaded
   * file only when deleting local files is allowed. Saves always stay. */
  removeGame: (id: string) => call<RemovedGame>("remove_game", { id }),
  allowDeleteLocal: () => call<boolean>("allow_delete_local"),
  setAllowDeleteLocal: (allowed: boolean) => call<boolean>("set_allow_delete_local", { allowed }),
  /** `gameId` lets the core match by the game's IGDB id too, not only its title. */
  playOptions: (platform: string, title: string, gameId?: string) => call<PlayOption[]>("play_options", { platform, title, sha1: null, gameId: gameId ?? null }),
  saveCompat: (id: string, options: string[]) => call<SaveCompatReport>("save_compat", { id, options }),
  githubAccount: () => call<GithubAccount>("github_account"),
  githubSignInStart: () => call<DeviceCode>("github_sign_in_start"),
  githubSignInPoll: (deviceCode: string) => call<SignIn>("github_sign_in_poll", { deviceCode }),
  githubSignOut: () => call<void>("github_sign_out"),
  settingsSyncPull: () => call<string | null>("settings_sync_pull"),
  settingsSyncPush: (content: string) => call<void>("settings_sync_push", { content }),
  /** Installed emulators' and ports' portable settings (those their Addon entry declares), by name. */
  configSyncRead: () => call<Record<string, unknown>>("config_sync_read"),
  /** Writes synced settings into their config files; returns the names that took. */
  configSyncWrite: (values: Record<string, unknown>) => call<string[]>("config_sync_write", { values }),
  setFavourite: (id: string, favourite: boolean) => call<void>("set_favourite", { id, favourite }),
  favouriteChoices: () => call<Record<string, Choice>>("favourite_choices"),
  mergeFavouriteChoices: (choices: Record<string, Choice>) =>
    call<Record<string, Choice>>("merge_favourite_choices", { choices }),
  /** Shortcuts other front ends open to play these games through Romora: side by side on the
   * Desktop, or one folder per console in any other Shortcuts folder. */
  createShortcuts: (games: Pick<Game, "id" | "name" | "platform">[]) => call<ShortcutReport>("create_shortcuts", { games: shortcutGames(games) }),
  /** The same shortcuts, but on the Desktop (Windows and Linux), side by side. */
  createDesktopShortcuts: (games: Pick<Game, "id" | "name" | "platform">[]) => call<ShortcutReport>("create_desktop_shortcuts", { games: shortcutGames(games) }),
  /** The game a shortcut asked to play since the last call, once. */
  takeLaunchRequest: () => call<string | null>("take_launch_request"),
  /** Desktop: brings the main window back (from the play window, or when a shortcut's game needs it). */
  showMainWindow: () => call<void>("show_main_window"),
  /** The small play window: the game it is about and its latest status. */
  playWindowState: () => call<PlayWindowState | null>("play_window_state"),
  /** The small play window has shown the result: close it (and quit when Romora was only opened for this game). */
  playWindowDone: () => call<void>("play_window_done"),
  /** Plays a game with the chosen (or best) way to play; progress comes as `game-status`. */
  /** `offline`: the player chose to play with this device's save while RomM couldn't be reached. */
  playGame: (id: string, option: string | null = null, pad: string | null = null, saveChoice: SaveChoice | null = null, offline = false) =>
    call<void>("play_game", { id, option, pad, saveChoice, offline }),
  /** Remembers the way to play, then downloads the ROM and installs it in the background. */
  prepareGame: (id: string, option: string | null) => call<string | null>("prepare_game", { id, option }),
  gameChoice: (id: string) => call<string | null>("game_choice", { id }),
  gameSetups: () => call<Record<string, GameSetup>>("game_setups"),
  portArt: (platform: string, title: string) => call<PortArt | null>("port_art", { platform, title }),
  /** Pictures from a port's or emulator's own README (its project's screenshots). */
  appPictures: (id: string) => call<string[]>("app_pictures", { id }),
  setGameChoice: (id: string, option: string) => call<void>("set_game_choice", { id, option }),
  /** Ports: whether Play hands the port the game, past its own launcher (off by default). */
  gameSkipToGame: (id: string) => call<boolean>("game_skip_to_game", { id }),
  setGameSkipToGame: (id: string, skip: boolean) => call<void>("set_game_skip_to_game", { id, skip }),
  runningGame: () => call<string | null>("running_game"),
  raAccount: () => call<RaAccount>("ra_account"),
  /** The password, when given, is used once to sign emulators in and is not kept. */
  raSignIn: (user: string, apiKey: string, password: string | null) =>
    call<RaAccount>("ra_sign_in", { user, apiKey, password }),
  raSignOut: () => call<void>("ra_sign_out"),
  raGameProgress: (id: string, refresh = false) => call<GameAchievements>("ra_game_progress", { id, refresh }),
  /** Opens (creating) the BIOS folder for a console. */
  openBiosFolder: (system: string) => call<void>("open_bios_folder", { system }),
  /** Opens the folder with a game's ROM or its saves in the file manager. */
  openGameFolder: (id: string, which: "rom" | "saves") => call<void>("open_game_folder", { id, which }),
  /** Gets BIOS files and writes the emulator's settings without starting the game. */
  setupGame: (id: string, option: string | null) => call<MissingBios | null>("setup_game", { id, option }),
  nativeSetup: (id: string, pad: string | null) => call<void>("native_setup", { id, pad }),
  nativeSetupAvailable: (id: string) => call<boolean>("native_setup_available", { id }),
  rommSignInAgain: (password: string) => call<void>("romm_sign_in_again", { password }),
  /** The RomM server and account Romora is signed in to. */
  rommAccount: () => call<{ url: string; username: string } | null>("romm_account"),
  /** Settings › RomM: signs in (games from RomM keep using it; otherwise it's for saves, BIOS and covers). */
  rommConnect: (url: string, username: string, password: string) => call<{ ok: boolean; message: string }>("romm_connect", { url, username, password }),
  rommDisconnect: () => call<void>("romm_disconnect"),
  /** Connects with the saved RomM sign-in and says how it went. */
  rommCheck: () => call<{ ok: boolean; message: string }>("romm_check"),
  downloadSettings: () => call<DownloadSettings>("download_settings"),
  setDownloadSettings: (settings: DownloadSettings) => call<DownloadSettings>("set_download_settings", { settings }),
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

/** A picture from the web as an <img> loads it: in the app, through Romora's cache folder
 * (fetched once, kept until Settings › Library empties the artwork cache); elsewhere as is.
 * Anything that isn't an https address (a cached file, data:) comes back unchanged. */
export function picture<T extends string | null | undefined>(url: T): T {
  return (inApp && url?.startsWith("https://") ? convertFileSrc(url, "picture") : url) as T;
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

/** Opens an app's store page: a Google Play link goes straight to the Play Store app
 * (market://), falling back to the web page where no store app takes it. */
export async function openStorePage(url: string): Promise<void> {
  const id = /^https:\/\/play\.google\.com\/store\/apps\/details\?id=([\w.]+)/.exec(url)?.[1];
  if (id && inApp) {
    try {
      return await openUrl(`market://details?id=${id}`);
    } catch {
      // No Play Store app here: the web page below.
    }
  }
  await openUrl(url);
}

/** Picks a storage path that can be moved by filesystem commands. On Android the picked folder is turned into its path. */
export async function pickFolder(title = "Choose a folder"): Promise<string | null> {
  return pickStorageFolder(call, () => mock.pickFolder(), title);
}

/** Picks a game library folder; Android returns a SAF selection that is handled by its storage bridge. */
export async function pickLibraryFolder(title = "Choose your games folder"): Promise<string | AndroidTreeSelection | null> {
  return platformPickLibraryFolder(call, () => mock.pickFolder(), title);
}


/** Picks a save file to import into a game. */
export async function pickSaveFile(): Promise<string | null> {
  return pickSave(() => mock.pickSaveFile());
}

/** Picks an Addon on this computer (its addon.json or a .zip of its folder). */
export async function pickAddonFile(): Promise<string | null> {
  return pickAddon(() => mock.pickAddonFile());
}

export function onProgress(cb: (p: Progress) => void): () => void {
  if (!inApp) return mock.on("download-progress", cb);
  const un = listen<Progress>("download-progress", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}

/** An Addon refreshed its catalog, or Addons changed: new ports and emulators to show in the Store. */
export function onCatalogChanged(cb: () => void): () => void {
  if (!inApp) return mock.on("catalog-changed", cb);
  const un = listen("catalog-changed", () => cb());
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

/** What is known about newer releases of ports and emulators changed. */
export function onAppUpdates(cb: (updates: AppUpdate[]) => void): () => void {
  if (!inApp) return mock.on("app-updates-changed", cb);
  const un = listen<AppUpdate[]>("app-updates-changed", (e) => cb(e.payload));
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

/** A game's saves need the player's decision after it closed (or when Android's quiet sync
 * finished). */
export function onSaveQuestion(cb: (q: SaveQuestion) => void): () => void {
  if (!inApp) return mock.on("save-question", cb);
  const un = listen<SaveQuestion>("save-question", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}

/** Only what a shortcut needs from each game. */
const shortcutGames = (games: Pick<Game, "id" | "name" | "platform">[]) => games.map((g) => ({ id: g.id, name: g.name, platform: g.platform }));

/** A game shortcut opened Romora (or reached the open window): ask `takeLaunchRequest` which game. */
export function onLaunchRequest(cb: () => void): () => void {
  if (!inApp) return () => {};
  const un = listen("launch-request", () => cb());
  window.addEventListener("romora-launch-request", cb); // Android
  return () => {
    void un.then((f) => f());
    window.removeEventListener("romora-launch-request", cb);
  };
}

/** Where a game is on its way to being played, and when it closes. */
export function onGameStatus(cb: (s: GameStatus) => void): () => void {
  if (!inApp) return mock.on("game-status", cb);
  const un = listen<GameStatus>("game-status", (e) => cb(e.payload));
  return () => void un.then((f) => f());
}
