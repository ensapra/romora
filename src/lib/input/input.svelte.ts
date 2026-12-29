// What the player is using right now, so hints and focus follow it at once.
import { prefs } from "$lib/state/prefs.svelte";
import type { Family } from "./pads";

export const input = $state({
  /** The last thing used. Touch counts as a pointer. */
  mode: "pointer" as "pointer" | "keyboard" | "pad",
  /** The controller last used, or "" with none connected. */
  padName: "",
  detected: "xbox" as Family,
});

/** How a controller's buttons are named and laid out: the setting, or what it looks like. */
export const familyOf = (detected: Family): Family => (prefs.buttonLayout === "auto" ? detected : prefs.buttonLayout);
/** The buttons to draw: those of the controller in use. */
export const family = () => familyOf(input.detected);

export function setMode(mode: typeof input.mode) {
  if (input.mode === mode) return;
  input.mode = mode;
  document.body.classList.toggle("pad", mode === "pad");
  // What has focus shows it (scripts/lib/focus-shown.mjs).
  document.body.classList.toggle("keys", mode !== "pointer");
}

/** The text field being typed into with the on-screen keyboard (ui/TextEntry.svelte), if any. */
export const typing = $state({ field: null as HTMLInputElement | HTMLTextAreaElement | null });
