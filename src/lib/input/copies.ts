// Android's WebView also sends a controller's buttons as keys: the d-pad as arrows, A as Enter, and B as
// Back once it is let go. Each press then arrives twice, in either order; the second is dropped. The
// keys go by where a button is, so they don't know that A and B mean the opposite on Nintendo's.
import { swapFace, type Action, type Family } from "./pads";

/** When a controller last held what a key copies; Infinity: it still does. */
const held = new Map<Action, number>();
/** When a key last did something by itself. */
const keyed = new Map<Action, number>();

export const copies = {
  padDown: (action: Action, family: Family) => void held.set(swapFace(action, family), Infinity),
  padUp: (action: Action, family: Family, now: number) => void held.set(swapFace(action, family), now),
  key: (key: Action, now: number) => void keyed.set(key, now),
  /** This button's key came first, and did it already. */
  ofKey: (action: Action, family: Family, now: number) => now - (keyed.get(swapFace(action, family)) ?? -Infinity) < 60,
  /** This key is a button's that is held, or was let go less than `within` ms ago. */
  ofPad: (key: Action, now: number, within: number) => now - (held.get(key) ?? -Infinity) < within,
  clear() {
    held.clear();
    keyed.clear();
  },
};
