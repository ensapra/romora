import type { Window } from "@tauri-apps/api/window";
import { inApp } from "$lib/api/api";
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
