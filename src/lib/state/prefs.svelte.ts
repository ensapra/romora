// Small UI preferences kept on this device.

import { libraryGroups, type LibraryGroup } from "$lib/utils/libraryGroups";

const libraryGroupIds: string[] = libraryGroups.map((g) => g.id);

export type ButtonLayout = "auto" | "xbox" | "playstation" | "switch";
export type ArtShape = "tall" | "square" | "wide";
export type Theme = "dark" | "light";
export type RevealMode = "never" | "hover" | "always";
export type HomeArtShape = "portrait" | "square";
/** The Store's sections, in the order the player put them; `on: false` hides one. */
export type StoreSectionId = "featured" | "forYou" | "emulators" | "popular" | "new" | "consoles";
export type StoreSection = { id: StoreSectionId; on: boolean };
export const storeSectionInfo: Record<StoreSectionId, { label: string; hint: string }> = {
  featured: { label: "New and trending", hint: "Big banner at the top" },
  forYou: { label: "For you", hint: "Ports of the games you have" },
  emulators: { label: "Most useful emulators", hint: "Emulators for the consoles you have games for" },
  popular: { label: "Popular", hint: "What most players install" },
  new: { label: "Recently added", hint: "The newest from your Addons" },
  consoles: { label: "Consoles", hint: "Every port and emulator, by console" },
};
const defaultStoreSections: StoreSection[] = [
  { id: "featured", on: true },
  { id: "forYou", on: true },
  { id: "emulators", on: true },
  { id: "popular", on: false },
  { id: "new", on: false },
  { id: "consoles", on: true },
];
/** Keeps the saved order, drops unknown ids and adds any new section at the end, hidden; except
 * the emulators row, which split off For you and so starts on, right after it. */
export function cleanStoreSections(raw: unknown): StoreSection[] {
  const known = Object.keys(storeSectionInfo) as StoreSectionId[];
  const out: StoreSection[] = [];
  if (Array.isArray(raw))
    for (const s of raw)
      if (s && known.includes(s.id) && !out.some((o) => o.id === s.id)) out.push({ id: s.id, on: s.on !== false });
  if (!out.length) return defaultStoreSections.map((s) => ({ ...s }));
  if (!out.some((o) => o.id === "emulators")) {
    const at = out.findIndex((o) => o.id === "forYou");
    out.splice(at < 0 ? out.length : at + 1, 0, { id: "emulators", on: true });
  }
  for (const id of known) if (!out.some((o) => o.id === id)) out.push({ id, on: false });
  return out;
}

/** When box art doesn't match the card: crop it, letterbox it, or let the card take its shape. */
export type ArtFit = "crop" | "frame" | "adapt";

type Prefs = {
  theme: Theme;
  buttonLayout: ButtonLayout;
  /** A light tick from the controller on a press. */
  controllerRumble: boolean;
  artShape: ArtShape;
  /** Cover height on a small-to-large scale, 1 to 10. */
  coverSize: number;
  showName: boolean;
  showPlatform: boolean;
  /** Shared game card artwork and metadata across Home and Library. */
  homeArtShape: HomeArtShape;
  artFit: ArtFit;
  homeTitleMode: RevealMode;
  homeConsoleMode: RevealMode;
  homeTagMode: RevealMode;
  /** The info and delete buttons in the cover's corner. */
  homeActionsMode: RevealMode;
  /** How the Library groups games. */
  libraryGroup: LibraryGroup;
  storeSections: StoreSection[];
  /** A blurred banner behind a game's or port's info. */
  infoWallpaper: boolean;
  /** Hide ports and emulators their source says were generated with AI. */
  hideAi: boolean;
  /** Show "Not signed in to RetroAchievements" in game info instead of hiding the section. */
  raSignedOutNote: boolean;
  /** Look for new versions at start and every few hours. */
  autoCheck: boolean;
  /** On by default. Desktop: download updates in the background, installed on "Restart now". Android: then tap Install. */
  autoInstall: boolean;
  /** On by default while Romora only publishes betas. Updates include beta pre-releases. */
  includeBeta: boolean;
};

const KEY = "romora-prefs";
const narrow = typeof matchMedia !== "undefined" && matchMedia("(max-width: 600px)").matches;
/** Known before the platform answers: the Android WebView says so in its user agent. */
const android = typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);
/** Defaults that differ per app (Android, phones, computers). The player's own choice always wins. */
const platformDefaults: Partial<Prefs> = android ? { coverSize: 5 } : narrow ? { coverSize: 6 } : {};
const defaults: Prefs = {
  theme: "dark",
  buttonLayout: "auto",
  controllerRumble: true,
  artShape: "tall",
  coverSize: 8,
  showName: true,
  showPlatform: true,
  homeArtShape: "square",
  artFit: "frame",
  homeTitleMode: "always",
  homeConsoleMode: "hover",
  homeTagMode: "hover",
  homeActionsMode: "hover",
  libraryGroup: "console",
  storeSections: defaultStoreSections,
  hideAi: false,
  infoWallpaper: true,
  raSignedOutNote: true,
  autoCheck: true,
  autoInstall: true,
  includeBeta: true,
  ...platformDefaults,
};

function load(): Prefs {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    const p = { ...defaults, ...raw };
    // Preserve older card preferences when upgrading to the shared grid controls.
    if (!("homeArtShape" in raw) && "artShape" in raw) p.homeArtShape = raw.artShape === "square" ? "square" : "portrait";
    if (!("homeTitleMode" in raw) && raw.showName === false) p.homeTitleMode = "never";
    if (!("homeConsoleMode" in raw) && raw.showPlatform === false) p.homeConsoleMode = "never";
    p.coverSize = Math.min(10, Math.max(1, Math.round(Number(p.coverSize) || defaults.coverSize)));
    delete p.perRow;
    if (p.theme !== "dark" && p.theme !== "light") p.theme = defaults.theme;
    if (!["auto", "xbox", "playstation", "switch"].includes(p.buttonLayout)) p.buttonLayout = defaults.buttonLayout;
    if (!["tall", "square", "wide"].includes(p.artShape)) p.artShape = defaults.artShape;
    if (p.homeArtShape !== "portrait" && p.homeArtShape !== "square") p.homeArtShape = defaults.homeArtShape;
    if (!["crop", "frame", "adapt"].includes(p.artFit)) p.artFit = defaults.artFit;
    p.storeSections = cleanStoreSections(p.storeSections);
    // "None" was replaced by "Type": a player who had it keeps a flat-ish view, sorted by kind.
    if ((p.libraryGroup as string) === "none") p.libraryGroup = "type";
    if (!libraryGroupIds.includes(p.libraryGroup)) p.libraryGroup = defaults.libraryGroup;
    for (const k of ["homeTitleMode", "homeConsoleMode", "homeTagMode", "homeActionsMode"] as const)
      if (!["never", "hover", "always"].includes(p[k])) p[k] = defaults[k];
    for (const k of ["showName", "showPlatform", "autoCheck", "autoInstall", "includeBeta", "raSignedOutNote", "hideAi", "infoWallpaper", "controllerRumble"] as const)
      if (typeof p[k] !== "boolean") p[k] = defaults[k];
    return p;
  } catch {
    return { ...defaults, storeSections: cleanStoreSections(null) };
  }
}

export const prefs = $state(load());

// What the GitHub settings sync of earlier versions kept here, its passphrase included.
try {
  for (const k of ["romora-sync-enabled", "romora-sync-passphrase", "romora-prefs-times", "romora-prefs-last", "romora-config-sync", "romora-configs", "romora-configs-seen"])
    localStorage.removeItem(k);
} catch {
  // Storage unavailable: nothing was kept either.
}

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
}

/** Change one preference and save it. */
export function setPref<K extends keyof typeof prefs>(key: K, value: (typeof prefs)[K]) {
  prefs[key] = value;
  savePrefs();
}

/** A shared height; even wide artwork fits inside a narrow viewport. */
export function coverHeight() {
  return `min(${48 + (prefs.coverSize - 1) * 24}px, calc((100vw - 64px) / 1.6))`;
}
