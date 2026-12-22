// Controller-first input. Reads gamepads (and the keyboard, which behaves the same way),
// moves focus spatially and turns buttons into app actions.
import { prefs } from "./prefs.svelte";
import { platformReady } from "$lib/platform/platform.svelte";
import { onAndroidBack } from "$lib/platform/lifecycle";

export type Family = "xbox" | "playstation" | "switch";
export type Action = "up" | "down" | "left" | "right" | "confirm" | "back" | "options" | "menu" | "prev" | "next" | "search";

export const pad = $state({
  /** A controller is connected and was used recently: show button glyphs. */
  active: false,
  name: "",
  detected: "xbox" as Family,
});

/** The glyph set to draw: the setting, or what the connected controller looks like. */
export function family(): Family {
  return prefs.buttonLayout === "auto" ? pad.detected : prefs.buttonLayout;
}

function detect(id: string): Family {
  const s = id.toLowerCase();
  // Xbox first: its pads are called "Xbox Wireless Controller", which the PlayStation test below
  // would otherwise match (Sony's pads report "Wireless Controller" alone).
  if (/045e|xbox|xinput/.test(s)) return "xbox";
  if (/054c|dualshock|dualsense|wireless controller|playstation|ps4|ps5/.test(s)) return "playstation";
  if (/057e|pro controller|joy-con|nintendo|switch/.test(s)) return "switch";
  return "xbox";
}

// ---------- Actions ----------

type Handler = (a: Action) => boolean | void;
const handlers: Handler[] = [];

/** Handlers run newest first; return true to stop. Returns an unregister function. */
export function onAction(h: Handler): () => void {
  handlers.push(h);
  return () => {
    const i = handlers.indexOf(h);
    if (i >= 0) handlers.splice(i, 1);
  };
}

function dispatch(a: Action) {
  for (let i = handlers.length - 1; i >= 0; i--) {
    if (handlers[i](a) === true) return;
  }
  defaultAction(a);
}

/** Only react while Romora is the window in front, so input meant for a running game is ignored. */
function inFront() {
  return !document.hidden && document.hasFocus();
}

function defaultAction(a: Action) {
  const el = document.activeElement as HTMLElement | null;
  // A controller cannot open a native select popup through a synthetic click.
  // Left/right (or A) changes its value; up/down still moves between settings.
  if (el instanceof HTMLSelectElement && (a === "left" || a === "right" || a === "confirm")) {
    const step = a === "left" ? -1 : 1;
    const next = Math.max(0, Math.min(el.options.length - 1, el.selectedIndex + step));
    const option = el.options[next];
    if (option && next !== el.selectedIndex && !option.disabled) {
      el.selectedIndex = next;
      el.dispatchEvent(new Event("change", { bubbles: true }));
    }
    return;
  }
  if (el instanceof HTMLInputElement && el.type === "range" && (a === "left" || a === "right")) {
    if (a === "left") el.stepDown();
    else el.stepUp();
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return;
  }
  switch (a) {
    case "up":
    case "down":
    case "left":
    case "right":
      move(a);
      break;
    case "confirm":
      if (wantsKeyboard(el)) typing.field = el;
      else if (el && el !== document.body) el.click();
      break;
    case "options":
      el?.dispatchEvent(new CustomEvent("romora-options", { bubbles: true }));
      break;
  }
}

// ---------- Spatial navigation ----------

// Buttons taken out of the tab order (title bar, scroll arrows) are mouse-only.
const FOCUSABLE = 'button:not(:disabled):not([tabindex="-1"]), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), summary, a[href], [tabindex="0"]';

/** What a controller can focus inside `root` (a selector), for focusFirst. */
export const focusableIn = (root: string) => FOCUSABLE.split(", ").map((s) => `${root} ${s}`).join(", ");

function scope(): ParentNode {
  const scopes = document.querySelectorAll("[data-nav-scope]");
  return scopes.length ? scopes[scopes.length - 1] : document;
}

function visible(el: Element) {
  const r = el.getBoundingClientRect();
  return !el.closest("[inert]") && r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
}

/** Focus an element so it looks the same as under the mouse: a controller (or the keyboard) moving
 * focus always counts as visible focus, even right after a click, so the hover-and-focus styles
 * every card, tile and button shares apply. Use this for every focus move a controller can cause. */
export function focusItem(el: HTMLElement | null | undefined, opts: { preventScroll?: boolean; visible?: boolean } = {}) {
  const visible = opts.visible ?? document.body.classList.contains("pad");
  el?.focus({ preventScroll: opts.preventScroll, focusVisible: visible } as FocusOptions);
}

/** Focus the first visible match in the open panel or page, or else the first focusable element.
 * The top bar comes last: a page's own items are where a controller starts. With `fallback:
 * false` only a match counts. Returns whether something got focus. */
export function focusFirst(selector = FOCUSABLE, opts: { fallback?: boolean } = {}): boolean {
  const el = firstUsable(selector) ?? (opts.fallback === false ? undefined : firstUsable(FOCUSABLE));
  focusItem(el, { visible: true });
  return !!el;
}

/** The first visible, enabled match in the open panel or page; the top bar only if nothing else. */
function firstUsable(selector: string): HTMLElement | undefined {
  const list = [...scope().querySelectorAll<HTMLElement>(selector)].filter((el) => visible(el) && !(el as HTMLButtonElement).disabled);
  return list.find((el) => !el.closest(BAR)) ?? list[0];
}

/** The top bar (tabs, search, settings) is only reached once nothing else lies that way, so Up
 * walks through the page first and leaves for the bar from its top row. */
const BAR = "[data-nav-bar]";

type Dir = "up" | "down" | "left" | "right";

/** How far `r` lies from `from` going `dir`, or null when it isn't that way. Measured edge to
 * edge, so a wide item (the Store's banner, a full-width button) and the cards under it line up
 * by what they overlap, not by their centres. An item must lie past the current one: a card at
 * the end of a row has nothing to its right, rather than jumping to the row below. */
function distance(from: DOMRect, r: DOMRect, dir: Dir): number | null {
  const horizontal = dir === "left" || dir === "right";
  // Overlap allowed between neighbours: the focused card grows a little (hover scale).
  const slack = Math.min(horizontal ? Math.min(from.width, r.width) : Math.min(from.height, r.height), 40) * 0.3;
  const gap =
    dir === "right" ? r.left - from.right : dir === "left" ? from.left - r.right : dir === "down" ? r.top - from.bottom : from.top - r.bottom;
  if (gap < -slack) return null;
  // Its far edge must also be past ours, so an item inside the current one isn't "beside" it.
  const past = dir === "right" ? r.right > from.right : dir === "left" ? r.left < from.left : dir === "down" ? r.bottom > from.bottom : r.top < from.top;
  if (!past) return null;
  // Sideways: zero while the two overlap across the direction, else the gap between them. Left
  // and right stay in their row (a row's last card has nothing beside it); up and down may step
  // to the nearest item of a shorter row.
  const across = horizontal
    ? Math.max(0, r.top - from.bottom, from.top - r.bottom)
    : Math.max(0, r.left - from.right, from.left - r.right);
  if (horizontal && across > 0) return null;
  // Prefer aligned edges within a row, but let vertical distance lead so a short,
  // left-aligned action between right-aligned rows cannot be skipped in both directions.
  const align = horizontal
    ? Math.min(Math.abs(r.top - from.top), Math.abs(r.bottom - from.bottom))
    : Math.min(Math.abs(r.left - from.left), Math.abs(r.right - from.right));
  return Math.max(0, gap) + across * 0.1 + align * 0.03;
}

function move(dir: Dir) {
  const root = scope();
  const current = document.activeElement as HTMLElement | null;
  if (!current || current === document.body || !(root as Node).contains(current)) {
    if (!recoverFocus()) focusFirst();
    return;
  }
  const from = current.getBoundingClientRect();
  const inBar = !!current.closest(BAR);
  const region = current.closest("[data-nav-region]");
  let best: HTMLElement | null = null;
  let bestScore = Infinity;
  let bestBar: HTMLElement | null = null;
  let bestBarScore = Infinity;
  for (const el of root.querySelectorAll<HTMLElement>(FOCUSABLE)) {
    if (el === current || !visible(el)) continue;
    let score = distance(from, el.getBoundingClientRect(), dir);
    if (score === null) continue;
    if (region && !region.contains(el)) score += 1e6;
    if (!inBar && el.closest(BAR)) {
      // The page leaves for the top bar only going up.
      if (dir === "up" && score < bestBarScore) {
        bestBarScore = score;
        bestBar = el;
      }
    } else if (score < bestScore) {
      bestScore = score;
      best = el;
    }
  }
  best ??= bestBar;
  if (best) {
    focusItem(best, { preventScroll: true, visible: true });
    // Leaving for the top bar: show the page from its top, not halfway down.
    if (best.closest(BAR) && !inBar) window.scrollTo({ top: 0, behavior: "smooth" });
    else best.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
  }
}

// ---------- Lost focus ----------

/** The last element a controller or keyboard had focused, and where it was. When it disappears
 * (a list re-renders, Play turns into Install, a dialog closes), focus goes back to the same
 * spot instead of falling off the page, so the next press never lands in the top bar. */
let lastFocus: { el: HTMLElement; rect: DOMRect; primary: boolean; key: string | undefined } | null = null;
let lostSince = 0;

function remember(e: FocusEvent) {
  const el = e.target;
  if (!(el instanceof HTMLElement) || el === document.body) return;
  lastFocus = { el, rect: el.getBoundingClientRect(), primary: el.hasAttribute("data-primary"), key: el.dataset.item ?? el.closest<HTMLElement>("[data-game-id]")?.dataset.gameId };
}

/** Puts focus back where it was lost: the same element if it is still there, else its twin (the
 * new primary action, the same game or item), else the nearest item to where it was. */
function recoverFocus(): boolean {
  const last = lastFocus;
  if (!last) return false;
  const root = scope();
  const usable = (el: HTMLElement) => visible(el) && !(el as HTMLButtonElement).disabled && (root as Node).contains(el);
  if (last.el.isConnected && usable(last.el) && last.el.matches(FOCUSABLE)) {
    focusItem(last.el, { preventScroll: true, visible: true });
    return true;
  }
  const items = [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(usable);
  if (!items.length) return false;
  const twin =
    (last.primary && items.find((el) => el.hasAttribute("data-primary"))) ||
    (last.key && items.find((el) => (el.dataset.item ?? el.closest<HTMLElement>("[data-game-id]")?.dataset.gameId) === last.key && el.matches("[data-card]")));
  const cx = last.rect.left + last.rect.width / 2;
  const cy = last.rect.top + last.rect.height / 2;
  const near = (el: HTMLElement) => {
    const r = el.getBoundingClientRect();
    return Math.hypot(r.left + r.width / 2 - cx, r.top + r.height / 2 - cy) + (el.closest(BAR) ? 1e6 : 0);
  };
  const el = twin || items.reduce((a, b) => (near(b) < near(a) ? b : a));
  focusItem(el, { preventScroll: true, visible: true });
  el.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
  return true;
}

/** Each frame while a controller is in use: once focus has been lost for a moment (long enough
 * for a closing panel or a gliding card to put it somewhere itself), recover it. */
function watchFocus(now: number) {
  const lost = document.body.classList.contains("pad") && (!document.activeElement || document.activeElement === document.body);
  if (!lost) {
    lostSince = 0;
    return;
  }
  if (!lostSince) lostSince = now;
  else if (now - lostSince > 450) {
    lostSince = 0;
    recoverFocus();
  }
}

// ---------- Panels ----------

/** A panel over the app (dialog, details, settings, search) takes the controller: it focuses its
 * first item matching `first` as soon as one shows (some panels measure themselves hidden first),
 * runs `onAction` before anything under it, and gives focus back to what had it when it closes.
 * Call from onMount and return what it returns. */
export function openPanel(opts: { first?: string | string[]; onBack?: () => void; onAction?: Handler; restore?: boolean } = {}): () => void {
  const previous = document.activeElement as HTMLElement | null;
  const wanted = [opts.first ?? []].flat();
  let tries = 0;
  let frame = 0;
  // Its preferred items first (they may arrive a moment later, e.g. Play once the ways to play
  // load); after a few frames anything in the panel.
  const focusSoon = () => {
    for (const sel of wanted) {
      const el = firstUsable(sel);
      if (el) return focusItem(el, { visible: true });
    }
    if ((!wanted.length || tries > 20) && focusFirst()) return;
    if (++tries < 90) frame = requestAnimationFrame(focusSoon);
  };
  queueMicrotask(focusSoon);
  // Panels own shortcuts as well as focus; unhandled directions and Confirm use navigation.
  const off = onAction((a) => {
    if (a === "back" && opts.onBack) {
      opts.onBack();
      return true;
    }
    return opts.onAction?.(a) === true || (!DIRS.has(a) && a !== "confirm");
  });
  return () => {
    cancelAnimationFrame(frame);
    off();
    if (opts.restore === false) return;
    if (previous && previous !== document.body && previous.isConnected) focusItem(previous, { preventScroll: true });
    // What had focus is gone (a list re-rendered): the next frames find its spot (recoverFocus).
  };
}

// ---------- Typing with a controller ----------

/** The text field a controller is typing into with the on-screen keyboard, if any. */
export const typing = $state({ field: null as HTMLInputElement | HTMLTextAreaElement | null });

const TEXT = 'input:not([type]), input[type="text"], input[type="search"], input[type="url"], input[type="email"], input[type="password"], input[type="number"], textarea';

/** A text field gets the on-screen keyboard when A is pressed on it, unless its panel has its own. */
function wantsKeyboard(el: Element | null): el is HTMLInputElement | HTMLTextAreaElement {
  return !!el && el.matches(TEXT) && !(el as HTMLInputElement).readOnly && !el.closest("[data-nav-scope]")?.querySelector("[data-osk]");
}

// ---------- Gamepad polling ----------

// Standard mapping: 0 bottom, 1 right, 2 left, 3 top, 4 LB, 5 RB, 8 view/select, 9 start, 12-15 d-pad.
const BUTTONS: Record<Action, number> = {
  confirm: 0, back: 1, options: 3, menu: 9, search: 8, prev: 4, next: 5,
  up: 12, down: 13, left: 14, right: 15,
};

const ALL: Action[] = ["up", "down", "left", "right", "confirm", "back", "options", "menu", "prev", "next", "search"];
const DIRS = new Set<Action>(["up", "down", "left", "right"]);
const held = new Map<Action, number>(); // action -> time of next repeat

function pressed(gp: Gamepad, a: Action, fam: Family): boolean {
  const button = fam === "switch" && (a === "confirm" || a === "back") ? 1 - BUTTONS[a] : BUTTONS[a];
  if (gp.buttons[button]?.pressed) return true;
  const [x = 0, y = 0] = gp.axes;
  const T = 0.55;
  return (a === "left" && x < -T) || (a === "right" && x > T) || (a === "up" && y < -T) || (a === "down" && y > T);
}

/** When each action was last pressed on a controller, to drop the copies some platforms also send as keys. */
const padPressedAt = new Map<Action, number>();

/** The controller to read: the most recently used one when several are connected. */
function activePad(): Gamepad | null {
  let best: Gamepad | null = null;
  for (const p of navigator.getGamepads?.() ?? []) {
    if (p && p.connected && (!best || p.timestamp > best.timestamp)) best = p;
  }
  return best;
}

/** The element the right stick scrolls: the focused element's scrollable parent, else the page. */
function scroller(): Element {
  let el = document.activeElement as Element | null;
  while (el && el !== document.body) {
    const s = getComputedStyle(el);
    if (/(auto|scroll)/.test(s.overflowY) && el.scrollHeight > el.clientHeight) return el;
    el = el.parentElement;
  }
  return document.scrollingElement ?? document.documentElement;
}

let pollFrame = 0;

function poll(now: number) {
  const gp = activePad();
  if (gp) {
    if (pad.name !== gp.id) {
      pad.name = gp.id;
      pad.detected = detect(gp.id);
    }
    if (!inFront()) {
      // A game or another app has focus: forget held buttons so nothing fires on return.
      for (const a of ALL) held.set(a, Infinity);
    } else {
      const fam = family();
      for (const a of ALL) {
        if (pressed(gp, a, fam)) {
          const next = held.get(a);
          if (next === undefined) {
            pad.active = true;
            document.body.classList.add("pad");
            padPressedAt.set(a, now);
            dispatch(a);
            held.set(a, now + 380);
          } else if (DIRS.has(a) && now >= next) {
            padPressedAt.set(a, now);
            dispatch(a);
            held.set(a, now + 110);
          }
        } else {
          held.delete(a);
        }
      }
      // Right stick scrolls long text and lists.
      const ry = gp.axes[3] ?? 0;
      if (Math.abs(ry) > 0.25) scroller().scrollBy({ top: ry * 18 });
    }
  } else if (pad.name) {
    held.clear();
    padPressedAt.clear();
    pad.name = "";
    pad.active = false;
    document.body.classList.remove("pad");
  }
  watchFocus(now);
  pollFrame = requestAnimationFrame(poll);
}

// ---------- Keyboard ----------

const KEYS: Record<string, Action> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  Escape: "back",
  i: "options",
  I: "options",
  PageUp: "prev",
  PageDown: "next",
};

// Keys a controller can also produce (Android turns the d-pad into arrow keys and A into Enter).
const PAD_KEYS: Record<string, Action> = { ...KEYS, Enter: "confirm", " ": "confirm" };

/** True when the same input just came from the controller, so the key is a copy. */
function echoOfPad(key: string) {
  const a = PAD_KEYS[key];
  const t = a && padPressedAt.get(a);
  return !!t && performance.now() - t < 150;
}

/** Ctrl+K (⌘K on a Mac) anywhere, or "/" when not typing, opens search. */
function isSearchKey(e: KeyboardEvent, typing: boolean) {
  if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "k") return true;
  return !typing && e.key === "/" && !e.ctrlKey && !e.metaKey && !e.altKey;
}

function onKey(e: KeyboardEvent) {
  if (pad.name && echoOfPad(e.key)) {
    e.preventDefault();
    return;
  }
  const typing = e.target instanceof Element && e.target.matches(TEXT);
  if (isSearchKey(e, typing)) {
    e.preventDefault();
    dispatch("search");
    return;
  }
  if (e.target instanceof HTMLSelectElement) return;
  const a = KEYS[e.key];
  if (!a) return;
  if (typing && a !== "up" && a !== "down" && a !== "back") return;
  // In a multi-line box the arrows and Enter edit text; only Esc leaves.
  if (e.target instanceof HTMLTextAreaElement && a !== "back") return;
  e.preventDefault();
  dispatch(a);
}

let started = false;
let stopActiveInput: (() => void) | undefined;
let activeOwner: symbol | undefined;

/** Registers one controller/keyboard input loop and returns a synchronous teardown. */
export function startInput(): () => void {
  const owner = Symbol("gamepad-input");
  let disposed = false;
  void platformReady().then(async () => {
    if (disposed || started) return;
    started = true;
    activeOwner = owner;

    const onMouseMove = () => {
      if (pad.active && !pad.name) pad.active = false;
      document.body.classList.remove("pad");
    };
    const onGamepadConnected = (e: GamepadEvent) => {
      pad.name = e.gamepad.id;
      pad.detected = detect(e.gamepad.id);
      pad.active = true;
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("focusin", remember);
    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("gamepadconnected", onGamepadConnected);
    pollFrame = requestAnimationFrame(poll);

    const stopBack = onAndroidBack(() => {
      const t = padPressedAt.get("back");
      if (!t || performance.now() - t > 300) dispatch("back");
    });
    const stop = () => {
      if (!started || activeOwner !== owner) return;
      started = false;
      activeOwner = undefined;
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("focusin", remember);
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("gamepadconnected", onGamepadConnected);
      cancelAnimationFrame(pollFrame);
      document.body.classList.remove("pad");
      if (stopActiveInput === stop) stopActiveInput = undefined;
      stopBack();
    };
    stopActiveInput = stop;

  }).catch(() => {
    // The layout surfaces platform detection errors and provides a retry action.
  });

  return () => {
    disposed = true;
    if (activeOwner === owner) stopActiveInput?.();
  };
}
