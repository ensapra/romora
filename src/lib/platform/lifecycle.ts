import { addPluginListener } from "@tauri-apps/api/core";
import { isAndroid } from "../platform.svelte";

export function onAndroidBack(callback: () => void): () => void {
  let disposed = false;
  let unregister: (() => Promise<void>) | undefined;
  if (!isAndroid() || typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return () => {};
  void import("@tauri-apps/api/app").then((app) => app.onBackButtonPress(() => {
    if (!disposed) callback();
  })).then((listener) => {
    if (disposed) void listener.unregister().catch(() => {});
    else unregister = () => listener.unregister();
  }).catch(() => {});
  return () => {
    disposed = true;
    if (unregister) void unregister().catch(() => {});
  };
}

export function onAndroidCopyProgress(callback: (payload: { jobId: string; received: number; total: number }) => void): (() => void) | null {
  if (!isAndroid()) return null;
  let disposed = false;
  let unregister: (() => void) | undefined;
  void addPluginListener<{ jobId: string; received: number; total: number }>("android-storage", "copy-progress", (payload) => {
    if (!disposed) callback(payload);
  })
    .then((listener) => {
      if (disposed) void listener.unregister().catch(() => {});
      else unregister = () => { void listener.unregister().catch(() => {}); };
    }).catch(() => {});
  return () => { disposed = true; unregister?.(); };
}
