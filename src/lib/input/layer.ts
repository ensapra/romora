// A layer in front of the app: a dialog, a details window, Settings, Search. `use:layer` keeps focus
// inside it, puts focus on its most useful item when it opens and back where it was when it closes.
import type { Action as SvelteAction } from "svelte/action";
import { focusable, focusItem, focusSoon } from "./focus";
import { enterLayer, leaveLayer } from "./layers";
import { giveBack, mark } from "./memory";

export interface Layer {
  /** What gets focus, best first (`focusSoon`). */
  first?: string | string[];
  /** Its place over the app (`openLevel`). None when it sits beside its list and both can be used (a
   * game's info beside the games). */
  level?: number;
  /** False when whoever closes it says where focus goes. */
  restore?: boolean;
}

export const layer: SvelteAction<HTMLElement, Layer | undefined> = (node, options = {}) => {
  const { first, level, restore = true } = options;
  if (level !== undefined) {
    node.setAttribute("data-nav-scope", "");
    enterLayer(node, level);
  }
  const before = mark();
  let stop = () => {};
  queueMicrotask(() => (stop = focusSoon(first, { within: node })));
  return {
    destroy() {
      stop();
      leaveLayer(node);
      // A moment later: the layer is still on the page while it is being taken down.
      if (restore) queueMicrotask(() => giveBack(before));
    },
  };
};

/** Tab stays in the layer in front, going round at its ends. Returns whether it was handled. */
export function keepTabInside(root: HTMLElement, back: boolean): boolean {
  if (root === document.body) return false;
  const items = focusable(root);
  const at = items.indexOf(document.activeElement as HTMLElement);
  if (!items.length || (at >= 0 && at !== (back ? 0 : items.length - 1))) return false;
  focusItem(back ? items[items.length - 1] : items[0]);
  return true;
}
