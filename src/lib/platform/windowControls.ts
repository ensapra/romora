import type { Window } from "@tauri-apps/api/window";
import { api, inApp } from "$lib/api/api";
import { platform } from "./platform.svelte";

export async function actOnWindow(action: (window: Window) => Promise<void>): Promise<void> {
  if (!inApp || !platform.info.capabilities.window_controls) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await action(getCurrentWindow());
}

export async function observeMaximized(onChange: (maximized: boolean) => void): Promise<() => void> {
  if (!inApp || !platform.info.capabilities.window_controls || platform.info.os === "macos") return () => {};
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const window = getCurrentWindow();
  onChange(await window.isMaximized());
  return window.onResized(async () => {
    try { onChange(await window.isMaximized()); } catch { /* Native window can close during the event. */ }
  });
}

/** Desktop: this webview is the small play window (play_window.rs), not Romora's main window. */
export const isPlayWindow =
  inApp && (window as unknown as { __TAURI_INTERNALS__?: { metadata?: { currentWindow?: { label?: string } } } }).__TAURI_INTERNALS__?.metadata?.currentWindow?.label === "play";

/** Desktop: shows the main window, e.g. when a shortcut's game needs a choice or info first.
 * Romora keeps it hidden while a game plays or a shortcut opened only the play window. */
export function revealMainWindow(): void {
  if (!inApp || !platform.info.capabilities.window_controls) return;
  void api.showMainWindow().catch(() => {});
}
