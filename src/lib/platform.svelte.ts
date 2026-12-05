export type PlatformOs = "windows" | "linux" | "macos" | "android" | "ios" | "unknown";
export type PlatformInfo = {
  os: PlatformOs;
  arch: string;
  catalog_id: string;
  capabilities: {
    window_controls: boolean;
    app_updates: "in_app" | "external" | "unavailable";
    storage_folder_selection: boolean;
    library_folder_selection: boolean;
    managed_app_installation: boolean;
    session_completion: "process_exit" | "return_to_app" | "unavailable";
  };
};

function previewInfo(): PlatformInfo {
  const ua = typeof navigator === "undefined" ? "" : navigator.userAgent;
  const os: PlatformOs = /android/i.test(ua) ? "android" : /iphone|ipad|ipod/i.test(ua) ? "ios" : /windows/i.test(ua) ? "windows" : /mac/i.test(ua) ? "macos" : /linux/i.test(ua) ? "linux" : "unknown";
  return {
    os, arch: "unknown", catalog_id: "unknown",
    capabilities: { window_controls: false, app_updates: "unavailable", storage_folder_selection: false, library_folder_selection: false, managed_app_installation: false, session_completion: "unavailable" },
  };
}

export const platform = $state<{ info: PlatformInfo; ready: boolean; error: string | null }>({ info: previewInfo(), ready: false, error: null });

let initialization: Promise<void> | undefined;
export function initializePlatform(load: () => Promise<PlatformInfo>): Promise<void> {
  if (initialization) return initialization;

  platform.ready = false;
  platform.error = null;
  let failed = false;
  const request = Promise.resolve()
    .then(load)
    .then((info) => { platform.info = info; })
    .catch((error: unknown) => {
      failed = true;
      platform.error = error instanceof Error ? error.message : String(error);
      throw error;
    })
    .finally(() => {
      if (initialization !== request) return;
      if (failed) initialization = undefined;
      else platform.ready = true;
    });
  initialization = request;
  return request;
}
export function platformReady(): Promise<void> {
  if (platform.ready) return Promise.resolve();
  return initialization ?? Promise.reject(new Error(platform.error ?? "Platform initialization has not started."));
}
export function isAndroid(): boolean { return platform.info.os === "android"; }
