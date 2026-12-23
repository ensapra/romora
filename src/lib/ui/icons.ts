// Every icon Romora draws, as the path of a 24 by 24 outline in the text's colour. Add one here and
// use it with `<Icon name="…" />`; a control never brings its own drawing.
export const ICONS = {
  // Tabs and places
  home: "m3 10 9-7 9 7v10a1 1 0 0 1-1 1h-5v-7H9v7H4a1 1 0 0 1-1-1z",
  library: "M3 4v16M7 4v16M11 6v14M16 4l5 15M2 20h20",
  store: "M4 9h16l-1 12H5L4 9zm3 0V6a5 5 0 0 1 10 0v3",
  settings: "M9.3 2.8L8.8 4.6L7.3 5.4L5.5 4.9L2.7 9.7L4.1 11L4.1 12.9L2.8 14.3L5.6 19L7.4 18.5L8.9 19.3L9.4 21.2L14.9 21.2L15.4 19.3L16.8 18.5L18.7 19L21.4 14.3L20 12.9L20 11L21.2 9.7L18.5 4.9L16.6 5.4L15.2 4.6L14.8 2.8zM9 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0",
  folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",

  // What it is
  game: "M7 3h10v18H7zM10 7h4M10 17h4",
  emulator: "M6 9h12a3 3 0 0 1 3 3v2a3 3 0 0 1-5.2 2H8.2A3 3 0 0 1 3 14v-2a3 3 0 0 1 3-3zM7 12v2M6 13h2M16 12.5h.01M18 14h.01",
  save: "M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6",
  /** Two overlapping squares: a port, a copy that isn't the original. */
  port: "M10.5 8h7A2.5 2.5 0 0 1 20 10.5v7a2.5 2.5 0 0 1-2.5 2.5h-7A2.5 2.5 0 0 1 8 17.5v-7A2.5 2.5 0 0 1 10.5 8zM16 5.5A1.5 1.5 0 0 0 14.5 4h-9A1.5 1.5 0 0 0 4 5.5v9A1.5 1.5 0 0 0 5.5 16",
  code: "M8 6l-5 6 5 6M16 6l5 6-5 6M13.5 4l-3 16",
  program: "M4 5h16v14H4zM4 9h16M7 7h.01",

  // What a button does
  play: "m8 4 13 8-13 8z",
  download: "M12 4v11m0 0-4.5-4.5M12 15l4.5-4.5M5 19h14",
  trash: "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3",
  search: "M4.5 11a6.5 6.5 0 1 0 13 0 6.5 6.5 0 1 0-13 0M16 16l4.5 4.5",
  refresh: "M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5",
  external: "M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5",
  close: "m6 6 12 12M18 6 6 18",
  back: "m14 6-6 6 6 6M8 12h12",
  left: "M15 6l-6 6 6 6",
  right: "M9 6l6 6-6 6",
  expand: "M6 9l6 6 6-6",
  up: "M12 19V5m0 0-6 6m6-6 6 6",
  down: "M12 5v14m0 0-6-6m6 6 6-6",
  shift: "M12 4 4 12h4.5v7h7v-7H20z",
  backspace: "M9 6h11v12H9l-5-6zM12.5 9.5l5 5M17.5 9.5l-5 5",

  // How something is
  check: "m4.5 12.5 5 5 10-11",
  info: "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0M12 11v5.5M12 7.6v.2",
  alert: "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0M12 7.5v6M12 16.8v.2",
  attention: "M12 5v9M12 19v.01",
  question: "M9 9a3 3 0 1 1 4.2 2.8c-.8.4-1.2 1-1.2 1.9M12 18v.01",
  noInstall: "M12 4v10m-4-4 4 4 4-4M5 19h14M4 4l16 16",
  noStart: "M8 5.5v13l10-6.5zM4 4l16 16",
  noSaves: "M5 4h11l3 3v13H5zM8 4v5h7V4M9 14l6 5M15 14l-6 5",
  noSync: "M7 18h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.2 9.1 4.5 4.5 0 0 0 7 18zM4 4l16 16",

  // The window's own buttons, where the platform has no font for them
  minimize: "M5 12.5h14",
  maximize: "M5.5 5.5h13v13h-13z",
  restore: "M8.5 8.5v-3h10v10h-3M5.5 8.5h10v10h-10z",
} as const;

export type IconName = keyof typeof ICONS;

/** Drawn solid instead of as an outline. */
export const SOLID: ReadonlySet<IconName> = new Set(["play"]);
