import type { AndroidFileSelection, AndroidTreeSelection } from "$lib/api/api";
import { isAndroid, platform, platformReady } from "./platform.svelte";

type Bridge = <T>(command: string) => Promise<T>;
const inApp = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/**
 * Android's folder picker answers with a tree URI. Romora reads and writes its folders by path
 * (with All files access), so only folders on the device's own storage can be used:
 * `.../tree/primary%3AGames` is `/storage/emulated/0/Games`, a card's `1234-ABCD:Games` is `/storage/1234-ABCD/Games`.
 */
export function androidTreePath(uri: string): string | null {
  const match = /^content:\/\/com\.android\.externalstorage\.documents\/tree\/([^/]+)$/.exec(uri);
  if (!match) return null;
  let id: string;
  try { id = decodeURIComponent(match[1]); } catch { return null; }
  const colon = id.indexOf(":");
  if (colon < 1) return null;
  const volume = id.slice(0, colon);
  const rest = id.slice(colon + 1).replace(/\/+$/, "");
  if (!/^(primary|[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4})$/.test(volume) || rest.split("/").some((part) => part === "..")) return null;
  const root = volume === "primary" ? "/storage/emulated/0" : `/storage/${volume}`;
  return rest ? `${root}/${rest}` : root;
}

export async function pickStorageFolder(call: Bridge, fallback: () => Promise<string | null>, title: string): Promise<string | null> {
  await platformReady();
  if (!inApp()) return fallback();
  if (!platform.info.capabilities.storage_folder_selection) throw new Error("Choosing storage folders is unavailable on this device.");
  if (isAndroid()) {
    const picked = await call<AndroidTreeSelection | null>("android_pick_tree");
    if (!picked) return null;
    const path = androidTreePath(picked.uri);
    if (!path) throw new Error("Choose a folder on this device's storage or SD card.");
    return path;
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}

export async function pickLibraryFolder(call: Bridge, fallback: () => Promise<string | null>, title: string): Promise<string | AndroidTreeSelection | null> {
  await platformReady();
  if (!inApp()) return fallback();
  if (isAndroid()) return call<AndroidTreeSelection | null>("android_pick_tree");
  if (!platform.info.capabilities.library_folder_selection) throw new Error("Choosing a library folder is unavailable on this device.");
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}

export async function pickImage(call: Bridge, fallback: () => Promise<string | null>): Promise<string | null> {
  await platformReady();
  if (!inApp()) return fallback();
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

/** A save file to import into a game (from another device, emulator or a backup). Desktop
 * only: Android's picker gives links, not files Romora can copy by path. */
export async function pickSave(fallback: () => Promise<string | null>): Promise<string | null> {
  await platformReady();
  if (!inApp()) return fallback();
  if (isAndroid()) throw new Error("Importing saves works on a computer for now.");
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: false, multiple: false, title: "Choose a save file" });
  return typeof picked === "string" ? picked : null;
}

/** An Addon on this computer: its `addon.json` (files beside it) or a `.zip` of its folder.
 * Desktop only: Android's picker gives links Romora can't read an Addon folder through. */
export async function pickAddon(fallback: () => Promise<string | null>): Promise<string | null> {
  await platformReady();
  if (!inApp()) return fallback();
  if (isAndroid()) throw new Error("Add Addons by address on Android.");
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: false, multiple: false, title: "Choose an Addon", filters: [{ name: "Addon", extensions: ["json", "zip"] }] });
  return typeof picked === "string" ? picked : null;
}
