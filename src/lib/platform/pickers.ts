import type { AndroidFileSelection, AndroidTreeSelection, RomSelection } from "../api";
import { isAndroid, platform, platformReady } from "../platform.svelte";

type Bridge = <T>(command: string) => Promise<T>;
const inApp = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function pickStorageFolder(fallback: () => Promise<string | null>, title: string): Promise<string | null> {
  await platformReady();
  if (!inApp()) return fallback();
  if (!platform.info.capabilities.storage_folder_selection) throw new Error("Choosing storage folders is unavailable on this device.");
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

export async function pickRoms(call: Bridge, fallback: () => Promise<RomSelection[]>): Promise<RomSelection[]> {
  await platformReady();
  if (!inApp()) return fallback();
  if (isAndroid()) return call<AndroidFileSelection[]>("android_pick_files");
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: false, multiple: true, title: "Choose ROM files" });
  return Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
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
