// Ports and emulators: the store, what is installed, versions, Android permissions.
import type { AppVersion } from "../api";
import { sleep, DAY, NOT_MINE } from "./core";
import { installedApps, storeItems } from "./sampleStore";
import { queue } from "./downloads";

// Versions per entry, kept while the page is open.
const versions = new Map<string, AppVersion[]>();
function versionsFor(id: string): AppVersion[] {
  if (!versions.has(id)) {
    const have = installedApps.get(id);
    const now = Math.floor(Date.now() / 1000);
    const list: AppVersion[] = [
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

/** Answers `cmd`, or `NOT_MINE` when it belongs to another part. */
export async function appsCommands<T>(cmd: string, args: any): Promise<T | typeof NOT_MINE> {
  switch (cmd) {
    case "native_setup_available":
      // No port in the preview ships a recomplauncher setup profile.
      return false as T;
    case "native_setup":
      throw "Port setup is not available in the preview";
    case "app_container":
      return { available: false, on: false } as T;
    case "set_app_container":
      return undefined as T;
    case "app_patching":
      return { available: false, on: false } as T;
    case "set_app_patching":
      return undefined as T;
    case "app_support":
      return (storeItems.find((i) => i.id === args.id)?.support ?? null) as T;
    case "app_versions":
      return versionsFor(args.id).map((v) => ({ ...v })) as T;
    case "install_app_version": {
      const list = versionsFor(args.id);
      for (const v of list) {
        if (v.version === args.version) v.installed = true;
        v.current = v.version === args.version;
      }
      installedApps.set(args.id, { id: args.id, version: args.version, file: "", path: "" });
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
        .filter((a) => a.version !== "v1.2.2" && a.version !== "latest")
        .map((a) => ({ id: a.id, current: a.version, latest: "v1.2.2", channel: "stable" })) as T;
    case "store_items":
      // UI tests can make the catalog late or unreadable.
      if (localStorage.getItem("romora-preview-slow-store") === "1") await sleep(2_000);
      if (localStorage.getItem("romora-preview-store-down")) throw "The catalog file is damaged";
      return storeItems as T;
    case "resolve_download": {
      if (args.id === "oot-reloaded") throw "No file of release linux-v0.1.0-beta is for this device";
      return {
        version: "v1.2.2",
        file: `${args.id}-windows.zip`,
        url: "",
        size: 48_000_000,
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
        { id: `app:${item.id}`, title: item.name, subtitle: "v1.2.2", kind: item.kind === "emulator" ? "emulator" : "recomp", steps: ["download", "verify", "extract", "install"], total: 48_000_000 },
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
      installedApps.delete(args.id);
      return undefined as T;
    default:
      return NOT_MINE;
  }
}
