import { isAndroid } from "./platform.svelte";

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
