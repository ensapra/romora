// The one way a component says what the buttons do on it. `use:controls` names them on the element
// they belong to; a press and the hints at the foot of the screen look them up the same way, so what
// the bar says is always what happens:
//   1. the focused element, then everything around it, up to the layer in front;
//   2. what a component in that layer claims wherever focus is (`anywhere`), innermost first;
//   3. what the element does by itself: a button is pressed, a field typed in, a slider moved.
import type { Action as SvelteAction } from "svelte/action";
import { recover } from "./memory";
import { focusItem, inBar, jump, move, scope, usable } from "./focus";
import { feel } from "./haptics";
import { typing } from "./input.svelte";
import { frontLayer } from "./layers";
import { isDirection, type Action } from "./pads";

export interface Control {
  /** What it does, in a word or two, for the hints. Without one it works but isn't mentioned. */
  label?: string;
  run: () => void;
}
type Claims = { [A in Action]?: Control | false | null };
export type Controls = Claims & {
  /** These apply wherever focus is in the layer, not only inside this element. */
  anywhere?: boolean;
};

const claims = new Map<HTMLElement, Controls>();

/** `use:controls={{ options: { label: "Info", run: openInfo } }}`. A `false` claims nothing. */
export const controls: SvelteAction<HTMLElement, Controls> = (node, value) => {
  claims.set(node, value);
  return {
    update: (next) => void claims.set(node, next),
    destroy: () => void claims.delete(node),
  };
};

const depth = (el: Element) => {
  let n = 0;
  for (let p = el.parentElement; p; p = p.parentElement) n++;
  return n;
};

// Text a controller types with the on-screen keyboard.
const TEXT = 'input:not([type]), input[type="text"], input[type="search"], input[type="url"], input[type="email"], input[type="password"], input[type="number"], textarea';
export const isTextField = (el: unknown): el is HTMLInputElement | HTMLTextAreaElement => el instanceof Element && el.matches(TEXT);

/** The layer in front has text to type, so a letter there is never a shortcut. */
export const takesText = () => [...(frontLayer()?.querySelectorAll(TEXT) ?? [])].some(usable);

function changeSelect(el: HTMLSelectElement, by: number, wrap = false) {
  const usable = [...el.options].filter((o) => !o.disabled);
  const at = usable.indexOf(el.options[el.selectedIndex]) + by;
  const next = usable[wrap ? (at + usable.length) % usable.length : at];
  if (!next || next.selected) return;
  el.value = next.value;
  el.dispatchEvent(new Event("change", { bubbles: true }));
}

function step(el: HTMLInputElement, by: number) {
  const before = el.value;
  if (by < 0) el.stepDown();
  else el.stepUp();
  if (el.value === before) return;
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}

/** What A does by itself on this element, in the words on it when they are short enough to show. */
function press(el: HTMLElement): Control {
  const click = () => el.click();
  // A panel with keys of its own (Search) is typed into with those.
  if (isTextField(el) && !el.readOnly) return { label: "Type", run: () => (el.closest("[data-nav-scope]")?.querySelector("[data-osk]") ? focusItem(el.closest("[data-nav-scope]")!.querySelector<HTMLElement>("[data-osk]")) : (typing.field = el)) };
  if (el instanceof HTMLSelectElement) return { label: "Next choice", run: () => changeSelect(el, 1, true) };
  if (el.dataset.hint) return { label: el.dataset.hint, run: click };
  const on = el.getAttribute("aria-pressed") ?? el.getAttribute("aria-checked");
  if (el.getAttribute("role") === "switch") return { label: on === "true" ? "Turn off" : "Turn on", run: click };
  if (el.getAttribute("role") === "radio") return { label: "Choose", run: click };
  if (el.hasAttribute("aria-expanded")) return { label: el.getAttribute("aria-expanded") === "true" ? "Show less" : "Show more", run: click };
  if (el instanceof HTMLInputElement) return { label: el.type === "checkbox" ? (el.checked ? "Turn off" : "Turn on") : "Select", run: click };
  const words = (el.getAttribute("aria-label") ?? el.textContent ?? "").replace(/\s+/g, " ").replace(/^[^\p{L}\p{N}]+/u, "").trim();
  return { label: inBar(el) ? "Open" : words && words.length <= 22 ? words : "Select", run: click };
}

function byItself(el: HTMLElement | null, action: Action): Control | null {
  if (!el || el === document.body) return null;
  // Kept in place, and in focus, until it can be used: until then there is nothing to press.
  if (action === "confirm") return el.getAttribute("aria-disabled") === "true" ? null : press(el);
  if (action !== "left" && action !== "right") return null;
  const by = action === "left" ? -1 : 1;
  if (el instanceof HTMLSelectElement) return { label: "Change", run: () => changeSelect(el, by) };
  if (el instanceof HTMLInputElement && (el.type === "range" || el.type === "number")) return { label: "Change", run: () => step(el, by) };
  return null;
}

/** What `action` does right now, or null. */
export function resolve(action: Action): Control | null {
  const root = scope();
  const focused = document.activeElement instanceof HTMLElement && root.contains(document.activeElement) ? document.activeElement : null;
  for (let el = focused; el; el = el === root ? null : el.parentElement) {
    const claim = claims.get(el)?.[action];
    if (claim) return claim;
  }
  let best: Control | null = null;
  let deepest = -1;
  for (const [node, c] of claims) {
    const claim = c.anywhere && c[action];
    if (!claim || !root.contains(node)) continue;
    const d = depth(node);
    if (d > deepest) [best, deepest] = [claim, d];
  }
  return best ?? byItself(focused, action);
}

/** Does what a button or key means here. `repeats` counts up while it is held. */
export function act(action: Action, repeats = 0) {
  const control = resolve(action);
  if (control) {
    control.run();
    if (repeats === 0 && action === "confirm") feel("press");
    return;
  }
  if (isDirection(action)) {
    const el = document.activeElement;
    if (!el || el === document.body || !scope().contains(el)) recover();
    else if (!move(action, repeats > 2) && repeats === 0) feel("edge");
  } else if (action === "pagePrev" || action === "pageNext") jump(action === "pageNext" ? 1 : -1);
  else if (action === "notice") focusItem(document.querySelector<HTMLElement>("[data-nav-notices] button"), { scroll: false });
}
