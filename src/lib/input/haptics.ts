// A light tick from the controller: on a press, and where a move has nowhere left to go. Off in
// Settings › Appearance, and silent on controllers that can't.
import { prefs } from "$lib/state/prefs.svelte";

const TICKS = { press: { duration: 18, weakMagnitude: 0.35, strongMagnitude: 0 }, edge: { duration: 28, weakMagnitude: 0.2, strongMagnitude: 0.12 } };

let current: Gamepad | null = null;
/** The controller in use, told by the input loop. */
export const feelOn = (pad: Gamepad | null) => void (current = pad);

export function feel(what: keyof typeof TICKS) {
  if (!prefs.controllerRumble) return;
  void current?.vibrationActuator?.playEffect?.("dual-rumble", TICKS[what]).catch(() => {});
}
