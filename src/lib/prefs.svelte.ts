// Small UI preferences kept on this device.

export type ButtonLayout = "auto" | "xbox" | "playstation" | "switch";
export type ArtShape = "tall" | "square" | "wide";
export type Theme = "dark" | "light";
export type RevealMode = "never" | "hover" | "always";
export type HomeArtShape = "portrait" | "square";

type Prefs = {
  theme: Theme;
  buttonLayout: ButtonLayout;
  artShape: ArtShape;
  /** Games per row in the grid, 2 to 10. */
  perRow: number;
  showName: boolean;
  showPlatform: boolean;
  /** Shared game card artwork and metadata across Home and Library. */
  homeArtShape: HomeArtShape;
  homeTitleMode: RevealMode;
  homeConsoleMode: RevealMode;
  homeTagMode: RevealMode;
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
  homeArtShape: "portrait",
  homeTitleMode: "always",
  homeConsoleMode: "always",
  homeTagMode: "hover",
  autoCheck: true,
  autoInstall: false,
};

function load(): Prefs {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    const p = { ...defaults, ...raw };
    // Preserve older card preferences when upgrading to the shared grid controls.
    if (!("homeArtShape" in raw)) p.homeArtShape = raw.artShape === "square" ? "square" : "portrait";
    if (!("homeTitleMode" in raw) && raw.showName === false) p.homeTitleMode = "never";
    if (!("homeConsoleMode" in raw) && raw.showPlatform === false) p.homeConsoleMode = "never";
    p.perRow = Math.min(10, Math.max(2, Math.round(Number(p.perRow) || defaults.perRow)));
    if (p.theme !== "dark" && p.theme !== "light") p.theme = defaults.theme;
    if (!["auto", "xbox", "playstation", "switch"].includes(p.buttonLayout)) p.buttonLayout = defaults.buttonLayout;
    if (!["tall", "square", "wide"].includes(p.artShape)) p.artShape = defaults.artShape;
    if (p.homeArtShape !== "portrait" && p.homeArtShape !== "square") p.homeArtShape = defaults.homeArtShape;
    for (const k of ["homeTitleMode", "homeConsoleMode", "homeTagMode"] as const)
      if (!["never", "hover", "always"].includes(p[k])) p[k] = defaults[k];
    for (const k of ["showName", "showPlatform", "autoCheck", "autoInstall"] as const)
      if (typeof p[k] !== "boolean") p[k] = defaults[k];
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
