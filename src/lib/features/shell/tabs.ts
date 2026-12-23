/** The app's sections, in the order the bumpers go through them. */
export const TABS = [
  { id: "play", label: "Home" },
  { id: "library", label: "Library" },
  { id: "store", label: "Store" },
  { id: "downloads", label: "Downloads" },
] as const;
export type Tab = (typeof TABS)[number]["id"];
