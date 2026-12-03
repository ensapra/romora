// Small UI preferences kept on this device.

export type ButtonLayout = "auto" | "xbox" | "playstation" | "switch";

const KEY = "romora-prefs";

function load(): { buttonLayout: ButtonLayout } {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return { buttonLayout: saved.buttonLayout ?? "auto" };
  } catch {
    return { buttonLayout: "auto" };
  }
}

export const prefs = $state(load());

export function savePrefs() {
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs));
  } catch {
    // Storage unavailable (private mode, sandboxed preview): keep it for this session only.
  }
}
