// App icons for ports and emulators, shared by every picture of one (Store tiles, rows, the
// banner): each place is tried in turn, and one that failed to load is skipped from then on.
import { SvelteSet } from "svelte/reactivity";
import type { StoreItem } from "$lib/api/api";
import { appIconUrls } from "$lib/utils/storeArt";
import { lib } from "./state.svelte";

const failed = new SvelteSet<string>();

/** Android: the app's own icon, as Android shows it once installed, else read from its downloaded APK. */
function deviceIcon(id: string): string | null {
  return lib.apps.find((a) => a.id === id)?.icon ?? lib.apkIcons[id] ?? null;
}

/** The icon to show for an entry now: the best place that hasn't failed. */
export function appIcon(item: StoreItem): string | null {
  return appIconUrls(item, deviceIcon(item.id)).find((u) => !failed.has(u)) ?? null;
}

/** An icon didn't load: the next place is tried. */
export function appIconFailed(url: string) {
  failed.add(url);
}
