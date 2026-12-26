// Setup, sources and the RomM account.
import type { SetupState } from "../api";
import { sleep, NOT_MINE } from "./core";
import { base, folders } from "./settings";

const KEY = "romora-preview-setup";
const SOURCES_KEY = "romora-preview-sources";
/** A place games come from, as the preview remembers it. */
type Source = {
  id: string;
  name: string;
  kind: "folder" | "romm";
  connected: boolean;
  error: string | null;
  path: string | null;
  url: string | null;
};
let memory: any = null;
export function store(value: any) {
  memory = value;
  try {
    if (value) localStorage.setItem(KEY, JSON.stringify(value));
    else localStorage.removeItem(KEY);
  } catch {}
}
function persistedSources(): Source[] {
  try {
    const stored = JSON.parse(localStorage.getItem(SOURCES_KEY) ?? "null");
    if (Array.isArray(stored)) return stored;
  } catch {}
  const current = setup();
  if (!current.source) return [];
  return [{
    id: "preview-primary", name: current.source === "romm" ? current.romm_url ?? "RomM server" : "Games folder",
    kind: current.source === "romm" ? "romm" : "folder", connected: true, error: null,
    path: current.local_path, url: current.romm_url,
  }];
}
function saveSources(sources: Source[]) {
  try { localStorage.setItem(SOURCES_KEY, JSON.stringify(sources)); } catch {}
}
export function savedSetup() {
  let saved: any = null;
  try {
    saved = JSON.parse(localStorage.getItem(KEY) ?? "null");
  } catch {
    saved = memory;
  }
  return saved;
}
export function setup(): SetupState {
  let saved = savedSetup();
  let sourceState: any[] | null = null;
  try {
    const parsed = JSON.parse(localStorage.getItem(SOURCES_KEY) ?? "null");
    if (Array.isArray(parsed)) sourceState = parsed;
  } catch {}
  // `?demo` skips the welcome screen, for screenshots.
  if (!saved && /[?&](demo|showcase)/.test(location.search) && sourceState?.length !== 0) saved = { source: "romm", url: "https://romm.home.lan", username: "pau" };
  return {
    source: saved?.source ?? null,
    romm_url: saved?.url ?? null,
    username: saved?.username ?? null,
    local_path: saved?.path ?? null,
    download_dir: folders.roms ?? `${base}\\roms`,
    save_target: "folder",
    saves_romm_url: saved?.savesAccount?.url ?? null,
    saves_sync_supported: saved?.source === "romm" || !!saved?.savesAccount,
    saves_sync_disabled_reason: saved?.source === "romm" || saved?.savesAccount ? null : "Save sync needs a RomM sign-in.",
    can_pick_folder: true,
  };
}
/** RomM can be made unreachable (`localStorage["romora-preview-romm-down"]` holds what it says),
 * to see and test how Romora behaves without it and once it is back. */
export const rommDown = () => {
  try {
    return localStorage.getItem("romora-preview-romm-down");
  } catch {
    return null;
  }
};
export function currentRommAccount(): { url: string; username: string } | null {
  const { romm_url: url, username } = setup();
  return url && username ? { url, username } : savedSetup()?.savesAccount ?? null;
}

/** Answers `cmd`, or `NOT_MINE` when it belongs to another part. */
export async function setupCommands<T>(cmd: string, args: any): Promise<T | typeof NOT_MINE> {
  switch (cmd) {
    case "setup_state":
      return setup() as T;
    case "romm_probe": {
      const url = String(args.url).trim();
      if (!url.includes(".") && !url.includes("localhost")) throw "Could not reach that address";
      const full = /^https?:\/\//i.test(url) ? url : `https://${url}`;
      return { url: full, version: "5.4.1", insecure: full.toLowerCase().startsWith("http://") } as T;
    }
    case "romm_login":
      if (!args.password) throw "Wrong username or password";
      store({ source: "romm", url: args.url, username: args.username });
      return undefined as T;
    case "set_local_folder":
      store({ source: "local", path: args.path });
      return { platforms: 5, games: 12 } as T;
    case "romm_sign_in_again":
      await sleep(400);
      localStorage.removeItem("romora-preview-romm-down");
      return undefined as T;
    case "romm_account":
      return currentRommAccount() as T;
    case "romm_disconnect": {
      const current = setup();
      const stored = savedSetup();
      if (current.source === "romm") {
        const [primary, ...otherSources] = persistedSources();
        const path = current.download_dir;
        if (primary) saveSources([{ ...primary, name: "Downloaded games", kind: "folder", path, url: null }, ...otherSources]);
        store({ source: "local", path, disconnectedLibrary: true, saveTarget: "folder" });
      } else {
        store({ ...stored, savesAccount: null, saveTarget: "folder" });
      }
      return undefined as T;
    }
    case "romm_connect":
    case "romm_check": {
      await sleep(700);
      if (cmd === "romm_connect") {
        if (!/^https?:\/\//.test(String(args.url))) throw "Type the server address, starting with https://";
        const current = setup();
        const stored = savedSetup();
        const account = { url: args.url, username: args.username };
        if (current.source === "romm" || stored?.disconnectedLibrary) {
          const [primary, ...otherSources] = persistedSources();
          if (primary) saveSources([{ ...primary, name: account.url, kind: "romm", path: null, url: account.url }, ...otherSources]);
          store({ source: "romm", ...account, saveTarget: current.save_target });
        } else {
          store({ ...stored, savesAccount: account });
        }
      }
      const rommAccount = currentRommAccount();
      if (!rommAccount) return { ok: false, message: "RomM is not set up" } as T;
      const down = rommDown();
      if (down) return { ok: false, message: down } as T;
      return { ok: true, message: `Connected to ${rommAccount.url.replace(/^https?:\/\//, "")} · RomM 4.4, signed in as ${rommAccount.username}` } as T;
    }
    default:
      return NOT_MINE;
  }
}
