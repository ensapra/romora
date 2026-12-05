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

export const platform = $state<{ info: PlatformInfo; ready: boolean }>({ info: previewInfo(), ready: false });

let initialization: Promise<void> | undefined;
export function initializePlatform(load: () => Promise<PlatformInfo>): Promise<void> {
  if (!initialization) {
    platform.ready = false;
    initialization = load().then((info) => { platform.info = info; }).catch((error) => {
      initialization = undefined;
      throw error;
    }).finally(() => {
      if (initialization) platform.ready = true;
    });
  }
  return initialization;
}
export function platformReady(): Promise<void> {
  return initialization ?? Promise.reject(new Error("Platform initialization has not started."));
}
export function isAndroid(): boolean { return platform.info.os === "android"; }
