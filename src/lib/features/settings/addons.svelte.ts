// Settings › Addons: the installed list, shared by the Addons page, each Addon's own page
// and the sidebar (which lists the Addons that have settings).
import { api, onCatalogChanged, type AddonView } from "$lib/api/api";

export const addons = $state<{ list: AddonView[] | null; busy: string; error: string }>({ list: null, busy: "", error: "" });

export const hasSettings = (a: AddonView) => a.fields.length > 0;

/** Runs one Addon action; the list refreshes from its result, and an error is kept to show. */
export async function addonDo(what: string, job: () => Promise<AddonView[] | AddonView | void>) {
  addons.busy = what;
  addons.error = "";
  try {
    const out = await job();
    addons.list = Array.isArray(out) ? out : await api.addons();
  } catch (error) {
    addons.error = String(error);
  } finally {
    addons.busy = "";
  }
}

/** Loads the list and keeps it current while Settings is open. Returns the unsubscribe. */
export function watchAddons(): () => void {
  api.addons().then((a) => { addons.list = a; }).catch((e) => (addons.error = String(e)));
  return onCatalogChanged(() => api.addons().then((a) => { addons.list = a; }).catch(() => {}));
}
