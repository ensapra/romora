// Keeps the UI its right size when Android moves Romora to a screen of another pixel density (a
// handheld's second screen). The WebView keeps drawing at the density it started with, so the
// page's viewport makes up the difference (src-tauri/android/SecondScreen.kt says the numbers).

import { api, inApp, type ScreenFit } from "$lib/api/api";

const NORMAL = "width=device-width, initial-scale=1, viewport-fit=cover";

/** The viewport for a page `width` pixels wide on a screen of `density`, drawn at `drawn`. */
export function viewportFor(fit: Partial<ScreenFit> | null | undefined, drawn: number): string {
  const { width = 0, density = 0 } = fit ?? {};
  if (!(width > 0 && density > 0 && drawn > 0) || Math.abs(density / drawn - 1) < 0.02) return NORMAL;
  const scale = (density / drawn).toFixed(4);
  return `width=${Math.round(width / density)}, initial-scale=${scale}, minimum-scale=${scale}, maximum-scale=${scale}, viewport-fit=cover`;
}

/** Sets it now and whenever the screen changes. */
export function followScreenFit(): () => void {
  if (!inApp) return () => {};
  const apply = (fit: ScreenFit) => {
    const meta = document.querySelector<HTMLMetaElement>('meta[name="viewport"]');
    const content = viewportFor(fit, window.devicePixelRatio);
    if (meta && meta.content !== content) meta.content = content;
  };
  const onChange = (e: Event) => apply((e as CustomEvent<ScreenFit>).detail);
  window.addEventListener("romora-screen-fit", onChange);
  api.screenFit().then(apply).catch(() => {});
  return () => window.removeEventListener("romora-screen-fit", onChange);
}
