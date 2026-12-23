// Setup, sources and the RomM account.
import type { SetupState, SourceInfo, SourceTypeInfo } from "../api";
import { sleep, NOT_MINE } from "./core";
import { base, folders } from "./settings";

const KEY = "romora-preview-setup";
const SOURCES_KEY = "romora-preview-sources";
let memory: any = null;
export function store(value: any) {
  memory = value;
  try {
    if (value) localStorage.setItem(KEY, JSON.stringify(value));
    else localStorage.removeItem(KEY);
  } catch {}
}
const sourceTypes: SourceTypeInfo[] = [
  { id: "romm", label: "RomM server", fields: [
    { id: "name", label: "Name (optional)", kind: "text", required: false },
    { id: "url", label: "Server address", kind: "text", required: true },
    { id: "username", label: "Username", kind: "text", required: true },
    { id: "password", label: "Password", kind: "password", required: true },
  ] },
  { id: "folder", label: "Local folder", fields: [
    { id: "name", label: "Name (optional)", kind: "text", required: false },
    { id: "path", label: "Folder", kind: "directory", required: true },
  ] },
];
function persistedSources(): SourceInfo[] {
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
function saveSources(sources: SourceInfo[]) {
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
  if (!saved && location.search.includes("demo") && sourceState?.length !== 0) saved = { source: "romm", url: "https://romm.home.lan", username: "pau" };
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
    case "list_source_types":
      return sourceTypes.filter((s) => s.id !== "romm") as T;
    case "list_sources": {
      const stored = persistedSources();
      saveSources(stored);
      return stored as T;
    }
    case "add_source": {
      const values = args.values ?? {};
      if (args.typeId === "folder") return await setupCommands("add_folder_source", { path: values.path, name: values.name }) as T;
      if (args.typeId === "romm") return await setupCommands("add_romm_source", { ...values }) as T;
      throw `Preview does not support source type ${args.typeId}`;
    }
    case "add_folder_source": {
      const sources = persistedSources();
      const path = String(args.path);
      const name = String(args.name ?? "").trim() || path.split(/[\\/]/).filter(Boolean).at(-1) || "Games folder";
      const source = { id: `folder-${Date.now()}`, name, kind: "folder", connected: true, error: null, path, url: null } as SourceInfo;
      const next = [...sources, source];
      saveSources(next);
      if (!sources.length) store({ source: "local", path });
      return source as T;
    }
    case "add_romm_source": {
      if (currentRommAccount()) throw "Romora uses one RomM connection. Change it in Settings › RomM.";
      if (!String(args.password ?? "")) throw "Wrong username or password";
      const sources = persistedSources();
      const url = String(args.url).trim().replace(/\/$/, "");
      const host = url.replace(/^https?:\/\//, "");
      const name = String(args.name ?? "").trim() || host;
      const source = { id: `romm-${Date.now()}`, name, kind: "romm", connected: true, error: null, path: null, url: url.startsWith("http") ? url : `https://${url}` } as SourceInfo;
      if (!sources.length) {
        saveSources([{ ...source, id: "legacy" }]);
        store({ source: "romm", url: source.url, username: args.username });
      } else {
        store({ ...savedSetup(), savesAccount: { url: source.url, username: args.username } });
      }
      return source as T;
    }
    case "remove_source": {
      const next = persistedSources().filter((s) => s.id !== args.id);
      saveSources(next);
      if (!next.length) store(null);
      return undefined as T;
    }
    // The preview runs in a browser, never on Android: the system pickers return nothing.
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
    case "reset_setup":
      store({}); // not null, so `?demo` doesn't sign straight back in
      return undefined as T;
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
    case "romm_login_saves":
      if (!args.password) throw "Wrong username or password";
      store({ ...savedSetup(), savesAccount: { url: args.url, username: args.username }, saveTarget: "romm" });
      return undefined as T;
    default:
      return NOT_MINE;
  }
}
