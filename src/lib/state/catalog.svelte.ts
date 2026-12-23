import { focusCardOf, focusPane, morphFocus } from "./focus.svelte";
// The Store's catalog entries, loaded once by the shell and shared, so any list of ports or
// emulators can show the same pictures as the Store. Also the one details window for an entry,
// which any screen can open (Store tiles, Library tiles, a game's ways to play).
import { api, type GameRef, type StoreItem, type Support } from "$lib/api/api";
import { registerConsoleNames } from "$lib/utils/consoles";
import { availableHere } from "$lib/utils/ports";

// Raw state: thousands of entries that never change in place. A deep proxy over them made every
// Store view slow; the list is replaced whole when the catalog changes.
let items = $state.raw<StoreItem[]>([]);
export const catalog = {
  get items() {
    return items;
  },
};
/** Whether the catalog was read yet, and what went wrong if it couldn't be. */
export const catalogLoad = $state({ done: false, error: "" });

let index = new Map<string, StoreItem>();
let indexed: StoreItem[] | null = null;

/** The entry with this id, found in a map rather than by scanning the list. */
export function catalogItem(id: string): StoreItem | undefined {
  if (indexed !== catalog.items) {
    indexed = catalog.items;
    index = new Map(catalog.items.map((i) => [i.id, i]));
  }
  return index.get(id);
}

let names: Promise<unknown> | undefined;
/** Reads the catalog. Console names come first, so the Store's folders never show a bare slug. */
export async function loadCatalog() {
  names ??= api.consoleNames().then(registerConsoleNames).catch(() => (names = undefined));
  try {
    const [list] = await Promise.all([api.storeItems(), names]);
    items = list;
    available.clear();
    catalogLoad.error = "";
  } catch (e) {
    catalogLoad.error = String(e);
  }
  catalogLoad.done = true;
}

/** The port or emulator whose info is open, anywhere in the app, and the list it was opened from
 * (shown beside it as a rail). `item` stands in for one the catalog no longer lists (an older
 * install), so it can still be looked at and removed. */
export const appSheet = $state({ id: null as string | null, item: null as StoreItem | null, rail: null as StoreItem[] | null });

/** Shows a port's or emulator's info at once; `openApp` is the same with the transition. */
export function showApp(id: string, item?: StoreItem, rail?: StoreItem[]) {
  appSheet.item = item ?? null;
  appSheet.rail = rail?.length ? rail : null;
  appSheet.id = id;
}
export function hideApp() {
  appSheet.id = null;
  appSheet.item = null;
  appSheet.rail = null;
}

export async function openApp(id: string, item?: StoreItem, rail?: StoreItem[]) {
  if (rail?.length && appSheet.id === id) return focusPane();
  // From a list: exactly an opened game's transition (the list fades into the rail).
  if (rail?.length && !appSheet.id) await morphFocus(() => showApp(id, item, rail), id);
  else showApp(id, item, rail);
}

/** Where a details window asks the shell to go: a game's info (by game id), or every port of
 * exactly one game in the Store (same console and game, see `sameGame`). */
export const nav = $state({ game: null as string | null, store: null as GameRef | null, storeConsole: null as string | null });

export async function closeApp() {
  const id = appSheet.id;
  // Without a rail the window covers the app, and gives focus back itself (input/layer.ts).
  if (!appSheet.rail) return hideApp();
  await morphFocus(hideApp, undefined, () => focusCardOf(id));
}

/** Whether an entry has a file for this device, asked once per entry per catalog. A listed
 * build can still have no matching file in its newest release; those aren't offered. */
const available = new Map<string, Promise<boolean>>();
export function downloadable(id: string): Promise<boolean> {
  let p = available.get(id);
  if (!p) {
    p = api.resolveDownload(id).then(
      () => true,
      // Only a clear "nothing for this device" hides it; a network hiccup doesn't.
      (e) => !/no file of release|has no build|has no published releases|has no stable release|on GitLab/i.test(String(e)),
    );
    available.set(id, p);
  }
  return p;
}

/** The ways to play that can actually be got here: installed ones, and ones Romora installs
 * here whose newest release has a file for this device. Checked together, so a list settles once. */
export async function withFiles<T extends { id: string; support?: Support | null }>(list: T[], installed: (id: string) => boolean): Promise<T[]> {
  const ok = await Promise.all(list.map((o) => (installed(o.id) ? true : availableHere(o, false) && downloadable(o.id))));
  return list.filter((_, i) => ok[i]);
}
