// Settings sync through a secret gist on the player's own GitHub account.
//
// Only harmless preferences are synced: the ones in prefs.svelte.ts (theme, grid, button
// icons). Never RomM addresses, sign-ins, tokens or folder paths. With a passphrase the
// preferences are encrypted on the device (PBKDF2 + AES-GCM) before they are uploaded, so
// the gist only holds ciphertext. Favourites sync separately, as GitHub stars.
import { api, inApp } from "./api";
import { github, onSignedIn } from "./github.svelte";
import { applyTheme, prefs, savePrefs } from "./prefs.svelte";

const ENABLED = "romora-sync-enabled";
const PASSPHRASE = "romora-sync-passphrase";
const UPDATED = "romora-prefs-updated";
const SYNCED_KEYS = ["theme", "buttonLayout", "artShape", "perRow", "showName", "showPlatform"] as const;

type Synced = Partial<Pick<typeof prefs, (typeof SYNCED_KEYS)[number]>>;
type Encrypted = { salt: string; iv: string; data: string };
type Payload = { v: 1; updated: string; prefs?: Synced; encrypted?: Encrypted };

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

function apply(remote: Synced) {
  for (const k of SYNCED_KEYS) {
    const v = remote[k];
    if (v !== undefined && typeof v === typeof prefs[k]) (prefs as Record<string, unknown>)[k] = v;
  }
  prefs.perRow = Math.min(10, Math.max(2, Math.round(Number(prefs.perRow) || 6)));
  applying = true;
  savePrefs();
  applying = false;
  applyTheme();
}

const ready = () => inApp && sync.enabled && !!github.login;
let applying = false;
let timer: number | undefined;

async function push() {
  if (!ready()) return;
  const passphrase = read(PASSPHRASE);
  const updated = read(UPDATED) ?? new Date().toISOString();
  const payload: Payload = passphrase
    ? { v: 1, updated, encrypted: await encrypt(JSON.stringify(snapshot()), passphrase) }
    : { v: 1, updated, prefs: snapshot() };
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

/** Fetches the synced settings and keeps whichever side changed last. */
export async function pull() {
  if (!ready()) return;
  sync.status = "syncing";
  sync.message = "";
  try {
    const text = await api.settingsSyncPull();
    if (!text) return void (await push());
    const remote = JSON.parse(text) as Payload;
    const local = read(UPDATED);
    if (local && local >= remote.updated) return void (await push());
    let synced = remote.prefs;
    if (remote.encrypted) {
      const passphrase = read(PASSPHRASE);
      if (!passphrase) {
        sync.status = "locked";
        sync.message = "Your synced settings are encrypted. Enter the passphrase to use them.";
        return;
      }
      try {
        synced = JSON.parse(await decrypt(remote.encrypted, passphrase));
      } catch {
        sync.status = "locked";
        sync.message = "That passphrase does not open your synced settings.";
        return;
      }
    }
    if (synced) apply(synced);
    write(UPDATED, remote.updated);
    sync.status = "synced";
    sync.lastSynced = new Date().toISOString();
  } catch (e) {
    sync.status = "error";
    sync.message = String(e);
  }
}

/** Called after every local preference change; uploads a moment later. */
function changed() {
  if (applying) return;
  write(UPDATED, new Date().toISOString());
  if (!ready() || sync.status === "locked") return;
  clearTimeout(timer);
  timer = window.setTimeout(push, 2000);
}

if (typeof window !== "undefined") window.addEventListener("romora-prefs", changed);
onSignedIn.add(() => void pull());

export function setSyncEnabled(on: boolean) {
  sync.enabled = on;
  write(ENABLED, on ? null : "off");
  if (on) void pull();
  else sync.status = "";
}

/** Sets or clears the passphrase. A new one re-encrypts what is on GitHub. */
export async function setPassphrase(passphrase: string) {
  write(PASSPHRASE, passphrase || null);
  sync.hasPassphrase = !!passphrase;
  if (sync.status === "locked") await pull();
  else await push();
}
