// Remembers what had focus, so going back somewhere (a tab, a closed dialog, a list that was
// redrawn) lands on the same thing, or the nearest to it, and focus is never lost to nowhere.
import { input } from "./input.svelte";
import { focusable, focusItem, focusSoon, inBar, isWaiting, reveal, scope, usable } from "./focus";

/** An item as it was when it had focus. */
export interface Mark {
  el: HTMLElement;
  rect: DOMRect;
  primary: boolean;
  /** What it stands for (a game, a folder, a port), to find it again once it has been drawn anew. */
  key: string | null;
  region: Element | null;
}

let last: Mark | null = null;
const byRegion = new WeakMap<Element, HTMLElement>();
const byPlace = new Map<string, Mark>();

const keyOf = (el: HTMLElement) => el.dataset.item ?? el.dataset.id ?? (el.matches("[data-card]") ? el.closest<HTMLElement>("[data-game-id]")?.dataset.gameId : undefined) ?? null;

const markOf = (el: HTMLElement): Mark =>
  ({ el, rect: el.getBoundingClientRect(), primary: el.hasAttribute("data-primary"), key: keyOf(el), region: el.closest("[data-nav-region]") });

/** The item that has focus now, to `goTo` later. */
export function mark(): Mark | null {
  const el = document.activeElement;
  // The mouse left nothing focused: there is nothing to go back to.
  if (input.mode === "pointer" && (!el || el === document.body)) return null;
  return el instanceof HTMLElement && el !== document.body ? markOf(el) : last;
}

export const remembered = (region: Element) => byRegion.get(region);

/** Follows focus (input/start.ts). `data-nav-place` names a part of the app that comes and goes, such
 * as a tab, so it can be returned to by name. */
export function noteFocus(e: FocusEvent) {
  const el = e.target;
  if (!(el instanceof HTMLElement) || el.closest("[data-nav-notices]")) return;
  last = markOf(el);
  byRegion.set(last.region && scope().contains(last.region) ? last.region : scope(), el);
  if (last.region) byRegion.set(last.region, el);
  for (let p = el.closest<HTMLElement>("[data-nav-place]"); p; p = p.parentElement?.closest<HTMLElement>("[data-nav-place]") ?? null) byPlace.set(p.dataset.navPlace!, last);
}

/** The same item as `m` if it is still here, or its twin: the new main button, the same game. */
function same(m: Mark, items: HTMLElement[]): HTMLElement | undefined {
  if (items.includes(m.el)) return m.el;
  return (m.key ? items.find((el) => keyOf(el) === m.key) : undefined) ?? (m.primary ? items.find((el) => el.hasAttribute("data-primary")) : undefined);
}

/** Focuses the marked item, its twin, or what is nearest to where it was; not the bar, unless it was
 * there. */
export function goTo(m: Mark | null): boolean {
  const el = m && (same(m, focusable()) ?? nearest(m));
  if (!el) return false;
  focusItem(el, { scroll: false });
  reveal(el, "instant");
  return true;
}

function nearest(m: Mark): HTMLElement | undefined {
  const items = focusable().filter((el) => !inBar(el) || inBar(m.el));
  if (!items.length) return;
  const x = m.rect.left + m.rect.width / 2;
  const y = m.rect.top + m.rect.height / 2;
  const away = (el: HTMLElement) => {
    const r = el.getBoundingClientRect();
    return Math.hypot(r.left + r.width / 2 - x, r.top + r.height / 2 - y) + (el.closest("[data-nav-region]") === m.region ? 0 : 1e4);
  };
  return items.reduce((a, b) => (away(b) < away(a) ? b : a));
}

/** From the pop-ups back to what had focus before them. */
export function leaveNotices() {
  (document.activeElement as HTMLElement | null)?.blur();
  recover();
}

/** Goes back into a named place: the item last used there if it still exists, else `first`. Of
 * several names the first one with anything left counts (an open folder's, then its tab's). */
export function enterPlace(places: string | string[], first?: string) {
  const marks = [places].flat().map((p) => byPlace.get(p));
  const find = () => {
    const items = focusable();
    return marks.map((m) => m && same(m, items)).find((el) => el);
  };
  const known = find();
  if (!known) return void focusSoon(first, { find });
  focusItem(known, { scroll: false });
  known.scrollIntoView({ block: "center", behavior: "instant" });
}

/** Gives focus back after something in front has closed. With the mouse only to the very item that
 * had it: going to the nearest one would scroll the page for nothing. */
export function giveBack(m: Mark | null) {
  if (input.mode !== "pointer") return void (goTo(m) || focusSoon());
  if (m && usable(m.el) && scope().contains(m.el)) focusItem(m.el, { scroll: false });
}

let lostSince = 0;

/** Called every frame while a controller or the keyboard is in use: focus that has been nowhere for
 * a moment (time enough for a closing dialog to put it somewhere itself) goes back. */
export function watchFocus(now: number) {
  const el = document.activeElement;
  if (el && el !== document.body && usable(el)) lostSince = 0;
  else if (!lostSince) lostSince = now;
  else if (now - lostSince > 120) {
    lostSince = 0;
    recover();
  }
}

/** Focus for when there is none: where it was, or the first item. A game or folder that is gone may
 * only be drawn anew (a list loading again), so it is looked for a moment before the nearest will do. */
export function recover() {
  const m = last;
  if (isWaiting()) return;
  if (!m?.key || same(m, focusable())) return void (goTo(m) || focusSoon());
  focusSoon([], { find: () => same(m, focusable()), fallback: () => nearest(m) });
}
