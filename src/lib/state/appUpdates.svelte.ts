// Newer releases of installed ports and emulators: what Romora's core knows about them, for the
// badge on a tile, the Update button in its info and the list in Downloads. The core decides
// what counts as an update and installs them by itself where the player lets it
// (src-tauri/src/app_updates).
import { api, onAppUpdates, onFinished, type AppUpdate } from "$lib/api/api";
import { catalogItem } from "./catalog.svelte";
import { installOver } from "./installs.svelte";
import { lib, loadApps } from "./state.svelte";
import { keepChecking } from "./updater.svelte";

const known = $state<{ list: AppUpdate[] }>({ list: [] });

/** Every update there is, of what is still installed. */
export const appUpdates = () => known.list.filter((u) => lib.apps.some((a) => a.id === u.id));
export const updateFor = (id: string) => appUpdates().find((u) => u.id === id);

/** Counts what was asked and announced, so a slow answer never replaces a newer one. */
let asked = 0;

/** Asks for the list again; the core keeps release lists for a while, so this is cheap. */
export async function checkAppUpdates() {
  const mine = ++asked;
  // Offline: what was found before still counts.
  const list = await api.appUpdates().catch(() => null);
  if (list && mine === asked) known.list = list;
}

/** Its new version is in Downloads already, where it shows its progress. */
export const updating = (id: string) => lib.jobs.some((j) => j.id === `app:${id}` && j.status !== "done");

/** Installs an update through Downloads, or puts it back in use when it is still kept here. A copy
 * from elsewhere is asked about first, like any install over one. */
export const updateApp = (u: AppUpdate) => installOver(u.id, catalogItem(u.id)?.name ?? u.id, () => install(u));

async function install(u: AppUpdate) {
  try {
    await api.installAppVersion(u.id, u.latest);
    await Promise.all([loadApps(), checkAppUpdates()]);
  } catch (e) {
    lib.notice = `Could not update to ${u.latest}: ${e}`;
  }
}

/** Looks for updates for as long as Romora runs, and again after anything is installed. */
export function startAppUpdateChecks(): () => void {
  const stops = [
    keepChecking(() => void checkAppUpdates()),
    onAppUpdates((list) => {
      asked++;
      known.list = list;
    }),
    onFinished((f) => void (f.id.startsWith("app:") && checkAppUpdates())),
  ];
  return () => stops.forEach((stop) => stop());
}
