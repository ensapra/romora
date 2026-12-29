// Ports and emulators: the store, what is installed, versions, Android permissions.
import type { AppVersion } from "../api";
import { sleep, DAY, NOT_MINE } from "./core";
import { installedApps, storeItems } from "./sampleStore";
import { askedVersion, queue } from "./downloads";
import { showcaseVersions } from "./showcase";

// Versions per entry, kept while the page is open.
const androidUa = () => typeof navigator !== "undefined" && /android/i.test(navigator.userAgent);
let patchingOn = true;
/** Android: a copy Romora didn't install. The samples were there before it ("latest"), and with
 * `romora-preview-foreign-apps` in localStorage so were the old ones; what it installs is its own. */
const fromElsewhere = (id: string) => {
  const version = installedApps.get(id)?.version;
  return androidUa() && patchingOn && (version === "latest" || (version === "v1.2.1" && localStorage.getItem("romora-preview-foreign-apps") === "1"));
};
/** Android with patching off: only a finished download tells that the copy here has another key. */
export const clashOf = (id: string) =>
  androidUa() && !patchingOn && installedApps.get(id)?.version === "v1.2.1" && localStorage.getItem("romora-preview-foreign-apps") === "1"
    ? `The ${storeItems.find((i) => i.id === id)?.name ?? id} on this device is signed with a different key, so Android won't let this one replace it. Back up its saves and uninstall it, then try again.`
    : null;
/** Bytes the old app container left on a phone that had one. */
let oldContainer = androidUa() ? 640_000_000 : 0;
const versions = new Map<string, AppVersion[]>();
export function versionsFor(id: string): AppVersion[] {
  if (!versions.has(id)) {
    const have = installedApps.get(id);
    const now = Math.floor(Date.now() / 1000);
    const list: AppVersion[] = showcaseVersions(id) ?? [
      { version: "v1.3.0-nightly", channel: "nightly", published: now - DAY, size: 48_000_000, installed: false, current: false },
      { version: "v1.3.0-beta", channel: "prerelease", published: now - 4 * DAY, size: 48_000_000, installed: false, current: false },
      { version: "v1.2.2", channel: "stable", published: now - 9 * DAY, size: 48_000_000, installed: false, current: false },
      { version: "v1.2.1", channel: "stable", published: now - 60 * DAY, size: 47_000_000, installed: false, current: false },
      { version: "v1.2.0", channel: "stable", published: now - 90 * DAY, size: 47_000_000, installed: false, current: false },
      { version: "v1.1.0-beta", channel: "prerelease", published: now - 120 * DAY, size: 46_000_000, installed: false, current: false },
      { version: "v1.1.0", channel: "stable", published: now - 150 * DAY, size: 46_000_000, installed: false, current: false },
      { version: "v1.0.0", channel: "stable", published: now - 300 * DAY, size: 45_000_000, installed: false, current: false },
    ];
    if (have) {
      const v = list.find((x) => x.version === have.version) ?? list[list.push({ version: have.version, channel: "stable", published: null, size: null, installed: false, current: false }) - 1];
      v.installed = v.current = true;
    }
    versions.set(id, list);
  }
  return versions.get(id)!;
}

/** An app's newest release. */
export const newest = (id: string) => showcaseVersions(id)?.[0] ?? { version: "v1.2.2", size: 48_000_000 };

/** With `romora-preview-stuck-saves`, a game's last saves can't be brought back before an uninstall. */
export const stuckSaves = (anyway: boolean) =>
  !anyway && localStorage.getItem("romora-preview-stuck-saves") === "1"
    ? { state: "would_lose", why: "Pokémon Emerald's last saves are still in it, and uninstalling deletes them. Emerald.sav makes the saves too large to sync" }
    : null;

/** Answers `cmd`, or `NOT_MINE` when it belongs to another part. */
export async function appsCommands<T>(cmd: string, args: any): Promise<T | typeof NOT_MINE> {
  switch (cmd) {
    case "native_setup_available":
      // No port in the preview ships a recomplauncher setup profile.
      return false as T;
    case "native_setup":
      throw "Port setup is not available in the preview";
    case "app_patching":
      return { available: androidUa(), on: patchingOn } as T;
    case "set_app_patching":
      patchingOn = args.on;
      return undefined as T;
    case "needs_reinstall":
      return fromElsewhere(args.id) as T;
    case "uninstall_for_reinstall": {
      if (stuckSaves(args.anyway)) return stuckSaves(args.anyway) as T;
      // As in Android's own screen, the player says yes or keeps the app.
      const gone = window.confirm(`Do you want to uninstall ${args.id}?`);
      if (gone) (installedApps.delete(args.id), versions.delete(args.id));
      return { state: gone ? "gone" : "kept" } as T;
    }
    case "old_container":
      return { size: oldContainer, not_copied: 0 } as T;
    case "clear_old_container":
      oldContainer = 0;
      return undefined as T;
    case "app_support":
      return (storeItems.find((i) => i.id === args.id)?.support ?? null) as T;
    case "app_versions":
      return versionsFor(args.id).map((v) => ({ ...v })) as T;
    case "install_app_version": {
      const item = storeItems.find((i) => i.id === args.id)!;
      if (fromElsewhere(args.id)) throw `${item.name} was installed from somewhere else, so Android won't update it with Romora's`;
      askedVersion.set(args.id, args.version);
      queue.add(
        { id: `app:${args.id}`, title: item.name, subtitle: args.version, kind: item.kind === "emulator" ? "emulator" : "recomp", steps: ["download", "verify", "extract", "install"], total: 48_000_000 },
        60_000_000,
      );
      return undefined as T;
    }
    case "use_app_version": {
      const list = versionsFor(args.id);
      if (!list.some((v) => v.version === args.version && v.installed)) throw `Version ${args.version} is not on this device`;
      for (const v of list) v.current = v.version === args.version;
      installedApps.set(args.id, { id: args.id, version: args.version, file: "", path: "" });
      return undefined as T;
    }
    case "remove_app_version": {
      const v = versionsFor(args.id).find((x) => x.version === args.version);
      if (v?.current) throw "That version is in use; pick another one first, or uninstall";
      if (v) v.installed = false;
      return undefined as T;
    }
    case "app_updates":
      return [...installedApps.values()]
        .filter((a) => a.version !== newest(a.id).version && a.version !== "latest" && !a.linked && storeItems.some((i) => i.id === a.id))
        .map((a) => ({ id: a.id, current: a.version, latest: newest(a.id).version, channel: "stable", declined: false })) as T;
    case "store_items":
      // UI tests can make the catalog late or unreadable.
      if (localStorage.getItem("romora-preview-slow-store") === "1") await sleep(2_000);
      if (localStorage.getItem("romora-preview-store-down")) throw "The catalog file is damaged";
      return storeItems as T;
    case "resolve_download": {
      if (args.id === "oot-reloaded") throw "No file of release linux-v0.1.0-beta is for this device";
      return {
        version: newest(args.id).version,
        file: `${args.id}-windows.zip`,
        url: "",
        size: newest(args.id).size,
        digest: null,
      } as T;
    }
    case "installed_apps":
      return [...installedApps.values()] as T;
    case "downloaded_app_icons":
      return {} as T;
    case "install_app": {
      const item = storeItems.find((i) => i.id === args.id)!;
      queue.add(
        { id: `app:${item.id}`, title: item.name, subtitle: newest(item.id).version, kind: item.kind === "emulator" ? "emulator" : "recomp", steps: ["download", "verify", "extract", "install"], total: newest(item.id).size },
        9_000_000,
      );
      return null as T;
    }
    case "link_app":
      await sleep(400);
      installedApps.set(args.id, { id: args.id, version: "", file: "", path: args.folder, linked: true });
      return undefined as T;
    case "uninstall_app":
      await sleep(900);
      if (stuckSaves(args.anyway)) return stuckSaves(args.anyway) as T;
      installedApps.delete(args.id);
      return { state: "gone" } as T;
    default:
      return NOT_MINE;
  }
}
