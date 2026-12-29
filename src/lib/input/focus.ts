// Reads the page for spatial.ts and moves focus. What can be focused is any enabled button, link or
// field; components only mark what the page's structure doesn't say:
//   data-nav-scope    a layer over the app (a dialog, Settings): focus stays inside the one in front (layers.ts)
//   data-nav-region   a part moves stay within while they can (a rail, a pane, the tabs)
//   data-nav-bar      the app's bar: entered on purpose only, never where focus starts or returns to
//   data-nav-box      items in it count as filling it (a slideshow, whose slides are on the move)
//   data-nav-section  a titled group the triggers jump between
//   data-nav-skip     reachable by mouse only, because Back or another button does the same
import { input } from "./input.svelte";
import { frontLayer } from "./layers";
import { remembered } from "./memory";
import type { Direction } from "./pads";
import { entryItem, nextItem, nextRegion, type Column, type Item, type Rect, type Region } from "./spatial";

// Buttons taken out of the tab order (scroll arrows, corner shortcuts) are for the mouse.
const FOCUSABLE = ["button", "input", "select", "textarea", "summary", "a[href]", '[tabindex="0"]']
  .map((s) => `${s}:not(:disabled, [tabindex="-1"], [data-nav-skip], [type="hidden"])`)
  .join(", ");
const REGION = "[data-nav-region]";
/** The open tab, section or game of a list. */
const CURRENT = '[aria-current]:not([aria-current="false"]), .selected > [data-card], .selected .art[data-card]';
const BAR = "[data-nav-bar]";

/** The layer in front: the pop-ups while focus is in them, else what was opened last, else the page. */
export function scope(): HTMLElement {
  const toast = document.activeElement?.closest<HTMLElement>("[data-nav-notices]");
  if (toast) return toast;
  // With no layer open, the app itself is one while an item's info is beside its list (Shell.svelte).
  return frontLayer() ?? document.querySelector<HTMLElement>("[data-nav-scope]") ?? document.body;
}

export const inBar = (el: Element) => !!el.closest(BAR);

/** On the page, drawn, and able to take focus. */
export function usable(el: Element | null | undefined): el is HTMLElement {
  if (!(el instanceof HTMLElement) || !el.isConnected || (el as HTMLButtonElement).disabled || el.closest("[inert]")) return false;
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
}

/** Everything in `root` a controller can reach, in page order. */
export const focusable = (root: ParentNode = scope()) => [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(usable);

const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Scrolls an item comfortably into view: its scroll margin (app.css) keeps the next row showing. */
export function reveal(el: HTMLElement, how: "smooth" | "instant" = "smooth") {
  el.scrollIntoView({ block: "nearest", inline: "nearest", behavior: calm() ? "instant" : how });
}

/** Focuses an element. Every focus move goes through here. It shows whenever a controller or the
 * keyboard is in use, even right after a click: the styles see to it (scripts/lib/focus-shown.mjs),
 * and newer webviews are asked to agree. */
export function focusItem(el: HTMLElement | null | undefined, opts: { scroll?: boolean } = {}) {
  el?.focus({ preventScroll: opts.scroll === false, focusVisible: input.mode !== "pointer" } as FocusOptions);
}

let waiting = 0;
export const isWaiting = () => waiting !== 0;

/** Focuses the most useful item of the layer in front, or of `within`: what `find` returns, else the
 * first match of `wanted`, best first. What it wants may show a moment later (a list still loading,
 * Play once the ways to play are known), so it keeps looking: after a third of a second anything
 * there will do (`fallback` picks it), and after a second and a half the bar, when that is all there
 * is. The player moving on by themselves ends it. Returns how to call it off. */
export function focusSoon(wanted: string | string[] = [], opts: { within?: HTMLElement; find?: () => HTMLElement | undefined; fallback?: () => HTMLElement | undefined } = {}): () => void {
  cancelAnimationFrame(waiting);
  waiting = 0;
  const selectors = [wanted].flat();
  const before = document.activeElement;
  let tries = 0;
  const attempt = () => {
    waiting = 0;
    const root = opts.within ?? scope();
    const now = document.activeElement;
    if (!root.isConnected || (now !== before && now !== document.body && root.contains(now))) return;
    const items = focusable(root);
    const own = items.filter((el) => !inBar(el));
    let el = opts.find?.();
    for (const selector of selectors) el ??= own.find((x) => x.matches(selector));
    if (tries > 20 || !(selectors.length || opts.fallback)) el ??= opts.fallback?.() ?? own[0];
    if (tries > 90) el ??= items.find((x) => x.matches(CURRENT)) ?? items[0];
    if (el) return focusItem(el);
    if (tries++ < 600) waiting = requestAnimationFrame(attempt);
  };
  attempt();
  const mine = waiting;
  return () => {
    if (waiting !== mine) return;
    cancelAnimationFrame(waiting);
    waiting = 0;
  };
}

// ---------- Moving ----------

/** The boxes around `el` that scroll, innermost first, and whether something pins it to one of them
 * (a header that stays while the rest scrolls under it). */
function surroundings(el: HTMLElement, root: HTMLElement, seen: Map<Element, { scrollers: Element[]; pinned: Element | null }>) {
  const known = seen.get(el);
  if (known) return known;
  const parent = el.parentElement;
  const up: { scrollers: Element[]; pinned: Element | null } = parent && el !== root ? surroundings(parent, root, seen) : { scrollers: [], pinned: null };
  let here = up;
  const style = getComputedStyle(el);
  if (style.position === "sticky") here = { ...here, pinned: el };
  if (el !== document.body && el.scrollHeight > el.clientHeight + 1 && /auto|scroll/.test(style.overflowY)) here = { scrollers: [el, ...here.scrollers], pinned: null };
  seen.set(el, here);
  return here;
}

function readItems(root: HTMLElement): Item<HTMLElement>[] {
  const seen: Parameters<typeof surroundings>[2] = new Map();
  return focusable(root).map((el) => {
    const region = el.closest(REGION);
    return { ref: el, rect: (el.closest("[data-nav-box]") ?? el).getBoundingClientRect(), region: region && root.contains(region) ? region : root, ...surroundings(el, root, seen) };
  });
}

/** Regions as boxes: the marked ones, and what is left of the page around them. */
function readRegions(items: Item<HTMLElement>[], except: unknown, root: HTMLElement, from: Rect): Region[] {
  return [...new Set(items.map((i) => i.region as HTMLElement))]
    .filter((id) => id !== except)
    .map((id) => {
      const own = items.filter((i) => i.region === id).map((i) => i.rect);
      // The page around the regions is as big as its items, not as the whole window.
      const box = id === root ? {
        left: Math.min(...own.map((r) => r.left)), top: Math.min(...own.map((r) => r.top)),
        right: Math.max(...own.map((r) => r.right)), bottom: Math.max(...own.map((r) => r.bottom)),
      } : id.getBoundingClientRect();
      // A bar fixed to an edge of the window lies past everything on that side, though the page scrolls under it.
      const fixed = getComputedStyle(id).position === "fixed" && inBar(id);
      if (!fixed) return { id, rect: box };
      const below = box.top > innerHeight / 2;
      return { id, rect: below ? { ...box, top: Math.max(box.top, from.bottom), bottom: Math.max(box.bottom, from.bottom + 1) } : { ...box, bottom: Math.min(box.bottom, from.top), top: Math.min(box.top, from.top - 1) } };
    });
}

/** Up and Down keep to the column they started in (spatial.ts); Left, Right or anything else moving
 * focus starts a new one. */
let column: { el: Element; at: Column } | null = null;

/** Where entering a region lands: its current entry (the open tab, game or section), else where it
 * was left, else the nearest item. */
function enter(region: Region, items: Item<HTMLElement>[], from: Rect, dir: Direction, at: Column): HTMLElement | null {
  const inside = items.filter((i) => i.region === region.id);
  const current = inside.find((i) => i.ref.matches(CURRENT))?.ref;
  if (current || inBar(region.id as Element)) return current ?? entryItem(from, inside, dir, at)?.ref ?? null;
  const last = remembered(region.id as Element);
  return inside.find((i) => i.ref === last)?.ref ?? entryItem(from, inside, dir, at)?.ref ?? null;
}

/** Moves focus one step. Returns whether there was anything that way. `fast`: a held direction. */
export function move(dir: Direction, fast = false): boolean {
  const root = scope();
  const current = document.activeElement as HTMLElement;
  const items = readItems(root);
  const from = items.find((i) => i.ref === current);
  if (!from) return false;
  const upright = dir === "up" || dir === "down";
  const at = upright && column?.el === current ? column.at : { left: from.rect.left, right: from.rect.right };
  let next = nextItem(from, items, dir, at)?.ref ?? null;
  if (!next) {
    // The bar is above or below, never beside.
    const regions = readRegions(items, from.region, root, from.rect).filter((r) => upright || inBar(current) || !inBar(r.id as Element));
    const region = nextRegion(from.rect, regions, dir, at);
    if (region) next = enter(region, items, from.rect, dir, at);
  }
  if (!next) return false;
  // A set of answers is entered at the one picked, whichever is nearest.
  const answers = next.closest('[role="radiogroup"]');
  if (answers && !answers.contains(current)) next = items.find((i) => answers.contains(i.ref) && i.ref.getAttribute("aria-checked") === "true")?.ref ?? next;
  focusItem(next, { scroll: false });
  column = upright ? { el: next, at } : null;
  // Leaving for the top bar shows the page from its top.
  if (inBar(next) && !inBar(current) && dir === "up") scrollTo({ top: 0, behavior: calm() ? "instant" : "smooth" });
  else reveal(next, fast ? "instant" : "smooth");
  return true;
}

// ---------- Jumping ----------

/** The titled groups in the layer in front that have something to focus. */
export const sections = () => [...scope().querySelectorAll<HTMLElement>("[data-nav-section]")].filter((s) => focusable(s).length);

/** Goes to the start of the next or previous titled group; in a single long list, a screenful. */
export function jump(by: 1 | -1): boolean {
  const current = document.activeElement as HTMLElement | null;
  const groups = sections();
  const here = groups.findIndex((s) => s.contains(current));
  const target = groups[here < 0 ? (by > 0 ? 0 : -1) : here + by];
  if (target) {
    focusItem(focusable(target)[0], { scroll: false });
    target.scrollIntoView({ block: "start", behavior: calm() ? "instant" : "smooth" });
    return true;
  }
  if (!current || current === document.body) return false;
  const start = current.getBoundingClientRect().top;
  const scrolled = () => scroller().scrollTop;
  const before = scrolled();
  let moved = false;
  for (let i = 0; i < 40; i++) {
    const region = document.activeElement!.closest(REGION);
    const last = document.activeElement as HTMLElement;
    if (!move(by > 0 ? "down" : "up", true)) break;
    if (document.activeElement!.closest(REGION) !== region) {
      focusItem(last);
      break;
    }
    moved = true;
    if (Math.abs(document.activeElement!.getBoundingClientRect().top + scrolled() - before - start) > innerHeight * 0.7) break;
  }
  return moved;
}

/** What the right stick scrolls: the box around the focused item, else the page. */
export function scroller(): Element {
  const root = scope();
  for (let el = document.activeElement; el && el !== document.body; el = el.parentElement) {
    if (el.scrollHeight > el.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(el).overflowY)) return el;
    if (el === root) break;
  }
  if (root !== document.body && root.scrollHeight > root.clientHeight + 1) return root;
  return document.scrollingElement ?? document.documentElement;
}
