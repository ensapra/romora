// Keeps the UI clear of Android's status and navigation bars. Its WebView reports
// env(safe-area-inset-*) as 0 when the app draws edge to edge, so the real insets come from the
// app (src-tauri/src/system_insets.rs) as --inset-* variables, which app.css folds into --safe-*.

import { api, inApp, type SystemInsets } from "$lib/api/api";

const sides = ["top", "right", "bottom", "left"] as const;

export function applyInsets(insets: Partial<SystemInsets> | null | undefined, root: HTMLElement = document.documentElement) {
  for (const side of sides) {
    const px = Number(insets?.[side]);
    if (Number.isFinite(px) && px > 0) root.style.setProperty(`--inset-${side}`, `${Math.round(px * 10) / 10}px`);
    else root.style.removeProperty(`--inset-${side}`);
  }
}

/** Reads the insets now and follows later changes (rotation, navigation mode). */
export function followSystemInsets(): () => void {
  if (!inApp) return () => {};
  const onChange = (e: Event) => applyInsets((e as CustomEvent<SystemInsets>).detail);
  window.addEventListener("romora-insets", onChange);
  api.systemInsets().then((insets) => applyInsets(insets)).catch(() => {});
  return () => window.removeEventListener("romora-insets", onChange);
}
