// The versions of a port or emulator that can be installed side by side.
// The commands (app_versions, install_app_version, remove_app_version, use_app_version) come
// with the Addons catalog work, which also moves these wrappers into api.ts. Until a build has
// them, the window falls back to the one version Install gets.
import { invoke } from "@tauri-apps/api/core";
import { api, inApp } from "./api";
import { lib } from "./state.svelte";

export type AppVersion = {
  version: string;
  channel: "stable" | "prerelease" | "nightly";
  /** Unix seconds. */
  published: number | null;
  /** Bytes of this device's file. */
  size: number | null;
  installed: boolean;
  /** The one Play starts. */
  current: boolean;
};

/** Preview only: a few made-up releases per entry, kept while the page is open. */
const sample = new Map<string, AppVersion[]>();
function sampleFor(id: string, latest: string, size: number): AppVersion[] {
  if (!sample.has(id)) {
    const have = lib.apps.find((a) => a.id === id);
    const day = 86_400;
    const now = Math.floor(Date.now() / 1000);
    const older = latest.replace(/(\d+)(?!.*\d)/, (n) => String(Math.max(0, Number(n) - 1)));
    sample.set(id, [
      { version: `${latest}-nightly`, channel: "nightly", published: now - day, size, installed: false, current: false },
      { version: latest, channel: "stable", published: now - 9 * day, size, installed: !!have, current: !!have },
      { version: older, channel: "stable", published: now - 60 * day, size, installed: false, current: false },
    ]);
  }
  return sample.get(id)!;
}

export async function appVersions(id: string): Promise<AppVersion[]> {
  if (inApp) {
    try {
      return await invoke<AppVersion[]>("app_versions", { id });
    } catch {
      // Older build: just the version Install gets.
    }
  }
  const d = await api.resolveDownload(id);
  if (!inApp) return sampleFor(id, d.version, d.size).map((v) => ({ ...v }));
  const have = lib.apps.find((a) => a.id === id);
  const list: AppVersion[] = [{ version: d.version, channel: "stable", published: null, size: d.size, installed: have?.version === d.version, current: have?.version === d.version }];
  if (have && have.version !== d.version) list.push({ version: have.version, channel: "stable", published: null, size: null, installed: true, current: true });
  return list;
}

/** In the preview, marks one version installed/current; in the app, calls the command. */
async function act(cmd: string, id: string, version: string, change: (list: AppVersion[]) => void) {
  if (inApp) return invoke<void>(cmd, { id, version });
  const list = sample.get(id);
  if (list) change(list);
}

export const installAppVersion = (id: string, version: string) =>
  act("install_app_version", id, version, (l) => {
    for (const v of l) if (v.version === version) v.installed = true;
    if (!l.some((v) => v.current)) for (const v of l) v.current = v.version === version;
  });
export const removeAppVersion = (id: string, version: string) =>
  act("remove_app_version", id, version, (l) => {
    for (const v of l) if (v.version === version && !v.current) v.installed = false;
  });
export const useAppVersion = (id: string, version: string) =>
  act("use_app_version", id, version, (l) => {
    for (const v of l) v.current = v.version === version && v.installed;
  });
