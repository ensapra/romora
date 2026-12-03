// Small UI preferences kept on this device.

export type ButtonLayout = "auto" | "xbox" | "playstation" | "switch";
export type ArtShape = "tall" | "square" | "wide";
export type Theme = "dark" | "light";

type Prefs = {
  theme: Theme;
  buttonLayout: ButtonLayout;
  artShape: ArtShape;
  /** Games per row in the grid, 2 to 10. */
  perRow: number;
  showName: boolean;
  showPlatform: boolean;
  /** Look for new versions at start and every few hours. */
  autoCheck: boolean;
  /** Opt-in. Desktop: download updates in the background, installed on "Restart now". */
  autoInstall: boolean;
};

const KEY = "romora-prefs";
const narrow = typeof matchMedia !== "undefined" && matchMedia("(max-width: 600px)").matches;
const defaults: Prefs = {
  theme: "dark",
  buttonLayout: "auto",
  artShape: "tall",
  perRow: narrow ? 3 : 6,
  showName: true,
  showPlatform: true,
  autoCheck: true,
  autoInstall: false,
};

function load(): Prefs {
  try {
    const p = { ...defaults, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
    p.perRow = Math.min(10, Math.max(2, Math.round(Number(p.perRow) || defaults.perRow)));
    return p;
  } catch {
    return { ...defaults };
  }
}

export const prefs = $state(load());

export function applyTheme() {
  document.documentElement.dataset.theme = prefs.theme;
}

export function savePrefs() {
  applyTheme();
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs));
  } catch {
    // Storage unavailable (private mode, sandboxed preview): keep it for this session only.
  }
  // Settings sync listens for this.
  if (typeof window !== "undefined") window.dispatchEvent(new Event("romora-prefs"));
}

export const artRatio: Record<ArtShape, string> = { tall: "3 / 4", square: "1 / 1", wide: "16 / 9" };
