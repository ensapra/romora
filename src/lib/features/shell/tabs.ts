/** The app's sections, in the order the bumpers go through them. */
export const TABS = [
  { id: "play", label: "Home", icon: "home" },
  { id: "library", label: "Library", icon: "library" },
  { id: "store", label: "Store", icon: "store" },
  { id: "downloads", label: "Downloads", icon: "download" },
] as const;
export type Tab = (typeof TABS)[number]["id"];
