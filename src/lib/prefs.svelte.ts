// Small UI preferences kept on this device.

export type ButtonLayout = "auto" | "xbox" | "playstation" | "switch";
export type ArtShape = "tall" | "square" | "wide";
export type ArtSize = "small" | "medium" | "large";

type Prefs = {
  buttonLayout: ButtonLayout;
  artShape: ArtShape;
  artSize: ArtSize;
  showName: boolean;
  showPlatform: boolean;
};

const KEY = "romora-prefs";
const defaults: Prefs = { buttonLayout: "auto", artShape: "tall", artSize: "medium", showName: true, showPlatform: true };

function load(): Prefs {
  try {
    return { ...defaults, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
  } catch {
    return { ...defaults };
  }
}

export const prefs = $state(load());

export function savePrefs() {
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs));
  } catch {
    // Storage unavailable (private mode, sandboxed preview): keep it for this session only.
  }
}

export const artRatio: Record<ArtShape, string> = { tall: "3 / 4", square: "1 / 1", wide: "16 / 9" };

/** Minimum card width in px; the grid fits as many columns as this allows. */
export function cardWidth(size: ArtSize, shape: ArtShape, narrow: boolean): number {
  const base = { small: 118, medium: 150, large: 210 }[size];
  const scaled = shape === "wide" ? base * 1.6 : shape === "square" ? base * 1.1 : base;
  return Math.round(narrow ? scaled * 0.7 : scaled);
}
