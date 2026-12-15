// Settings sync through a secret gist on the player's own GitHub account.
//
// Only harmless preferences are synced: the ones in prefs.svelte.ts (theme, grid, button
// icons). Never RomM addresses, sign-ins, tokens or folder paths. With a passphrase the
// preferences are encrypted on the device (PBKDF2 + AES-GCM) before they are uploaded, so
// the gist only holds ciphertext. ★ favourite choices sync here too.
//
// Everything works without GitHub. Each setting and each ★ choice remembers when it was
// last changed, so when the player signs in (even long after), the device and the gist
// are merged key by key and the newest change wins: nothing from either side is lost.
//
// Emulators' and ports' portable settings (graphics, enhancements, bindings: whatever their
// Addon entry declares) sync the same way, key by key, read from and written into their own
// config files. A setting this device has never changed yields to the gist's copy, so a new
// device takes the player's settings; a program installed later gets them too.
import { api, inApp, onGameStatus, type Choice } from "$lib/api/api";
import { github, onSignedIn } from "./github.svelte";
import { applyTheme, cleanStoreSections, prefs, savePrefs } from "./prefs.svelte";
import { libraryGroups } from "$lib/utils/libraryGroups";

const ENABLED = "romora-sync-enabled";
const PASSPHRASE = "romora-sync-passphrase";
const TIMES = "romora-prefs-times";
const LAST = "romora-prefs-last";
const CONFIG_SYNC = "romora-config-sync";
// Every synced emulator and port setting known (this device's and the gist's), stamped.
const CONFIGS = "romora-configs";
// What each setting held in its config file on this device when last read or written.
const CONFIGS_SEEN = "romora-configs-seen";
// Not perRow: how many games fit a row depends on the device's screen, so each keeps its own.
const SYNCED_KEYS = ["theme", "buttonLayout", "artShape", "showName", "showPlatform", "homeArtShape", "artFit", "homeTitleMode", "homeConsoleMode", "homeTagMode", "homeActionsMode", "libraryGroup", "storeSections", "hideAi", "infoWallpaper", "raSignedOutNote"] as const;

type Synced = Partial<Pick<typeof prefs, (typeof SYNCED_KEYS)[number]>>;
type Encrypted = { salt: string; iv: string; data: string };
type Stamped = Record<string, { value: unknown; at: number }>;
type Body = { prefs: Stamped; favourites: Record<string, Choice>; configs?: Stamped };
type Payload =
  | { v: 1; updated: string; prefs?: Synced; encrypted?: Encrypted }
  | { v: 2; body?: Body; encrypted?: Encrypted };

const read = (k: string) => {
  try {
    return localStorage.getItem(k);
  } catch {
    return null;
  }
};
const write = (k: string, v: string | null) => {
  try {
    if (v === null) localStorage.removeItem(k);
    else localStorage.setItem(k, v);
  } catch {}
};

export const sync = $state({
  enabled: read(ENABLED) !== "off",
  /** Emulators' and ports' settings sync too. */
  configs: read(CONFIG_SYNC) !== "off",
  hasPassphrase: !!read(PASSPHRASE),
  status: "" as "" | "syncing" | "synced" | "locked" | "error",
  message: "",
  lastSynced: null as string | null,
});

// --- encryption -------------------------------------------------------------

const b64 = (b: ArrayBuffer | Uint8Array) => btoa(String.fromCharCode(...new Uint8Array(b)));
const unb64 = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

async function key(passphrase: string, salt: Uint8Array) {
  const base = await crypto.subtle.importKey("raw", new TextEncoder().encode(passphrase), "PBKDF2", false, ["deriveKey"]);
  return crypto.subtle.deriveKey(
    { name: "PBKDF2", salt: salt as BufferSource, iterations: 310_000, hash: "SHA-256" },
    base,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt", "decrypt"],
  );
}

async function encrypt(text: string, passphrase: string): Promise<Encrypted> {
  const salt = crypto.getRandomValues(new Uint8Array(16));
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, await key(passphrase, salt), new TextEncoder().encode(text));
  return { salt: b64(salt), iv: b64(iv), data: b64(data) };
}

async function decrypt(e: Encrypted, passphrase: string): Promise<string> {
  const plain = await crypto.subtle.decrypt(
    { name: "AES-GCM", iv: unb64(e.iv) as BufferSource },
    await key(passphrase, unb64(e.salt)),
    unb64(e.data) as BufferSource,
  );
  return new TextDecoder().decode(plain);
}

// --- sync -------------------------------------------------------------------

function snapshot(): Synced {
  return Object.fromEntries(SYNCED_KEYS.map((k) => [k, prefs[k]])) as Synced;
}

const readJson = <T>(k: string, fallback: T): T => {
  try {
    return JSON.parse(read(k) ?? "") as T;
  } catch {
    return fallback;
  }
};

/** When each synced setting was last changed on this device (0 = never). */
function times(): Record<string, number> {
  return readJson<Record<string, number>>(TIMES, {});
}

function stamped(): Stamped {
  const t = times();
  return Object.fromEntries(SYNCED_KEYS.map((k) => [k, { value: prefs[k], at: t[k] ?? 0 }]));
}

function apply(remote: Synced) {
  for (const k of SYNCED_KEYS) {
    const v = remote[k];
    if (v !== undefined && validSynced(k, v)) (prefs as Record<string, unknown>)[k] = v;
  }
  prefs.storeSections = cleanStoreSections(prefs.storeSections);
  applying = true;
  savePrefs();
  applying = false;
  write(LAST, JSON.stringify(snapshot()));
  applyTheme();
}

function validSynced(k: (typeof SYNCED_KEYS)[number], v: unknown): boolean {
  if (k === "showName" || k === "showPlatform" || k === "raSignedOutNote" || k === "hideAi" || k === "infoWallpaper") return typeof v === "boolean";
  if (k === "theme") return v === "dark" || v === "light";
  if (k === "buttonLayout") return ["auto", "xbox", "playstation", "switch"].includes(v as string);
  if (k === "artShape") return ["tall", "square", "wide"].includes(v as string);
  if (k === "homeArtShape") return v === "portrait" || v === "square";
  if (k === "artFit") return ["crop", "frame", "adapt"].includes(v as string);
  if (k === "libraryGroup") return libraryGroups.some((g) => g.id === v);
  if (k === "storeSections") return Array.isArray(v) && v.length > 0;
  return v === "never" || v === "hover" || v === "always";
}

/** Per setting, the newer of this device and the gist. */
function mergePrefs(remote: Stamped) {
  const t = times();
  const take: Synced = {};
  for (const k of SYNCED_KEYS) {
    const r = remote[k];
    if (r && r.at > (t[k] ?? 0)) {
      (take as Record<string, unknown>)[k] = r.value;
      t[k] = r.at;
    }
  }
  write(TIMES, JSON.stringify(t));
  apply(take);
}

// --- emulator and port settings ------------------------------------------------

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/**
 * Brings this device's emulator and port settings into the known set: one changed in its
 * program since last time is stamped now; one seen for the first time counts as never changed.
 * Then gist settings (`remote`) merge in, newest change winning, and whatever this device's
 * files lack is written there. A file that can't be written now (a game is running) is tried
 * again next time, and its old value is not mistaken for a change.
 */
async function syncConfigs(remote: Stamped = {}): Promise<boolean> {
  const known = readJson<Stamped>(CONFIGS, {});
  const seen = readJson<Record<string, unknown>>(CONFIGS_SEEN, {});
  let changed = false;
  const local = sync.configs ? await api.configSyncRead() : {};
  for (const [k, v] of Object.entries(local)) {
    if (k in seen && !same(seen[k], v)) {
      known[k] = { value: v, at: Date.now() };
      changed = true;
    } else if (!known[k]) {
      known[k] = { value: v, at: 0 };
      changed = true;
    }
    seen[k] = v;
  }
  for (const [k, r] of Object.entries(remote)) {
    const l = known[k];
    if (!l || r.at > l.at || (l.at === 0 && r.at === 0 && !same(l.value, r.value))) known[k] = r;
  }
  if (sync.configs) {
    const due = Object.fromEntries(Object.entries(known).filter(([k, r]) => k in local && !same(local[k], r.value)).map(([k, r]) => [k, r.value]));
    if (Object.keys(due).length) for (const k of await api.configSyncWrite(due)) seen[k] = due[k];
  }
  write(CONFIGS, JSON.stringify(known));
  write(CONFIGS_SEEN, JSON.stringify(seen));
  return changed;
}

const ready = () => inApp && sync.enabled && !!github.login;
let applying = false;
let timer: number | undefined;

async function push() {
  if (!ready()) return;
  const passphrase = read(PASSPHRASE);
  const body: Body = { prefs: stamped(), favourites: await api.favouriteChoices(), configs: readJson<Stamped>(CONFIGS, {}) };
  const payload: Payload = passphrase
    ? { v: 2, encrypted: await encrypt(JSON.stringify(body), passphrase) }
    : { v: 2, body };
  sync.status = "syncing";
  try {
    await api.settingsSyncPush(JSON.stringify(payload, null, 2));
    sync.status = "synced";
    sync.message = "";
    sync.lastSynced = new Date().toISOString();
  } catch (e) {
    sync.status = "error";
    sync.message = String(e);
  }
}

/** Reads the gist's contents as a body, decrypting when needed; null when locked. */
async function open(remote: Payload): Promise<Body | null> {
  let inner: unknown = remote.v === 2 ? remote.body : remote.prefs;
  if (remote.encrypted) {
    const passphrase = read(PASSPHRASE);
    if (!passphrase) {
      sync.status = "locked";
      sync.message = "Your synced settings are encrypted. Enter the passphrase to use them.";
      return null;
    }
    try {
      inner = JSON.parse(await decrypt(remote.encrypted, passphrase));
    } catch {
      sync.status = "locked";
      sync.message = "That passphrase does not open your synced settings.";
      return null;
    }
  }
  if (remote.v === 2) return (inner as Body) ?? { prefs: {}, favourites: {} };
  // Version 1 held plain values and one timestamp for all of them.
  const at = Date.parse(remote.updated) || 0;
  const old = (inner ?? {}) as Record<string, unknown>;
  return { prefs: Object.fromEntries(Object.entries(old).map(([k, value]) => [k, { value, at }])), favourites: {} };
}

/** Merges this device with the gist (newest change per setting and ★ wins) and uploads the result. */
export async function pull() {
  if (!ready()) return;
  sync.status = "syncing";
  sync.message = "";
  try {
    const text = await api.settingsSyncPull();
    if (text) {
      const body = await open(JSON.parse(text) as Payload);
      if (!body) return;
      mergePrefs(body.prefs ?? {});
      await api.mergeFavouriteChoices(body.favourites ?? {});
      await syncConfigs(body.configs ?? {});
    } else {
      await syncConfigs();
    }
    await push();
  } catch (e) {
    sync.status = "error";
    sync.message = String(e);
  }
}

/** Called after every local change; stamps what changed and uploads a moment later. */
function changed() {
  if (applying) return;
  const before = readJson<Synced>(LAST, {});
  const now = snapshot();
  const t = times();
  for (const k of SYNCED_KEYS) if (JSON.stringify(before[k]) !== JSON.stringify(now[k])) t[k] = Date.now();
  write(TIMES, JSON.stringify(t));
  write(LAST, JSON.stringify(now));
  if (!ready() || sync.status === "locked") return;
  clearTimeout(timer);
  timer = window.setTimeout(push, 2000);
}

// The first run only records the current values; they count as never changed.
if (read(LAST) === null) write(LAST, JSON.stringify(snapshot()));
if (typeof window !== "undefined") window.addEventListener("romora-prefs", changed);
onSignedIn.add(() => void pull());
// A program saves its settings when it closes: after each game, pick up what the player changed.
if (inApp)
  onGameStatus((s) => {
    if (s.stage !== "finished" && s.stage !== "returned_to_app") return;
    if (!ready() || sync.status === "locked") return;
    void syncConfigs().then((changed) => {
      if (!changed) return;
      clearTimeout(timer);
      timer = window.setTimeout(push, 2000);
    });
  });

export function setSyncEnabled(on: boolean) {
  sync.enabled = on;
  write(ENABLED, on ? null : "off");
  if (on) void pull();
  else sync.status = "";
}

/** Turns syncing emulators' and ports' settings on or off (takes effect on the next sync). */
export function setConfigSync(on: boolean) {
  sync.configs = on;
  write(CONFIG_SYNC, on ? null : "off");
}

/** Sets or clears the passphrase. A new one re-encrypts what is on GitHub. */
export async function setPassphrase(passphrase: string) {
  write(PASSPHRASE, passphrase || null);
  sync.hasPassphrase = !!passphrase;
  if (sync.status === "locked") await pull();
  else await push();
}
