import { fadeOutInfo, morphFocus } from "./focus.svelte";
// The Store's catalog entries, loaded once by the shell and shared, so any list of ports or
// emulators can show the same pictures as the Store. Also the one details window for an entry,
// which any screen can open (Store tiles, Library tiles, a game's ways to play).
import { api, type StoreItem, type Support } from "$lib/api/api";
import { availableHere } from "$lib/utils/ports";

// Raw state: thousands of entries that never change in place. A deep proxy over them made every
// Store view slow; the list is replaced whole when the catalog changes.
export const catalog = $state.raw({ items: [] as StoreItem[] });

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

export function setCatalog(items: StoreItem[]) {
  catalog.items = items;
  available.clear();
}

/** The entry whose details window is open, anywhere in the app. `item` stands in for one the
 * catalog no longer lists (an older install), so it can still be looked at and removed. */
/** The open port or emulator, and the list it was opened from (shown beside it as a rail). */
export const appSheet = $state({ id: null as string | null, item: null as StoreItem | null, rail: null as StoreItem[] | null });

export async function openApp(id: string, item?: StoreItem, rail?: StoreItem[], glide = true) {
  const set = () => {
    appSheet.item = item ?? null;
    appSheet.rail = rail?.length ? rail : null;
    appSheet.id = id;
  };
  // From a list: exactly an opened game's transition (the list's cards glide into the rail).
  // Without glide (coming back from another screen) the window just fades in.
  if (rail?.length && glide) await morphFocus(set, appSheet.id ? null : id);
  else set();
}
/** Where a details window asks the shell to go: a game's info (by game id), or the Store
 * searched for a game's title (every port of that game). */
export const nav = $state({ game: null as string | null, store: null as string | null, storeConsole: null as string | null });

export async function closeApp(glide = true) {
  const clear = () => {
    appSheet.id = null;
    appSheet.item = null;
    appSheet.rail = null;
  };
  if (appSheet.rail && glide) await morphFocus(clear);
  else {
    if (!glide) await fadeOutInfo();
    clear();
  }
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
