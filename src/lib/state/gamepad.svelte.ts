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
  switch (a) {
    case "up":
    case "down":
    case "left":
    case "right":
      move(a);
      break;
    case "confirm":
      if (el && el !== document.body) el.click();
      break;
    case "options":
      el?.dispatchEvent(new CustomEvent("romora-options", { bubbles: true }));
      break;
  }
}

// ---------- Spatial navigation ----------

// Buttons taken out of the tab order (title bar, scroll arrows) are mouse-only.
const FOCUSABLE = 'button:not(:disabled):not([tabindex="-1"]), input:not(:disabled), select:not(:disabled), a[href], [tabindex="0"]';

function scope(): ParentNode {
  const scopes = document.querySelectorAll("[data-nav-scope]");
  return scopes.length ? scopes[scopes.length - 1] : document;
}

function visible(el: Element) {
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
}

/** Focus an element so it looks the same as under the mouse: a controller (or the keyboard) moving
 * focus always counts as visible focus, even right after a click, so the hover-and-focus styles
 * every card, tile and button shares apply. Use this for every focus move a controller can cause. */
export function focusItem(el: HTMLElement | null | undefined, opts: { preventScroll?: boolean; visible?: boolean } = {}) {
  const visible = opts.visible ?? document.body.classList.contains("pad");
  el?.focus({ preventScroll: opts.preventScroll, focusVisible: visible } as FocusOptions);
}

/** Focus the first visible match in the open panel or page, or else the first focusable element. */
export function focusFirst(selector = FOCUSABLE) {
  const usable = (el: HTMLElement) => visible(el) && !(el as HTMLButtonElement).disabled;
  const el =
    [...scope().querySelectorAll<HTMLElement>(selector)].find(usable) ??
    [...scope().querySelectorAll<HTMLElement>(FOCUSABLE)].find(usable);
  focusItem(el, { visible: true });
}

/** The top bar (tabs, search, settings) is only reached once nothing else lies that way, so Up
 * walks through the page first and leaves for the bar from its top row. */
const BAR = "[data-nav-bar]";

function move(dir: "up" | "down" | "left" | "right") {
  const root = scope();
  const current = document.activeElement as HTMLElement | null;
  if (!current || current === document.body || !(root as Node).contains(current)) {
    focusFirst();
    return;
  }
  const from = current.getBoundingClientRect();
  const fx = from.left + from.width / 2;
  const fy = from.top + from.height / 2;
  const inBar = !!current.closest(BAR);
  let best: HTMLElement | null = null;
  let bestScore = Infinity;
  let bestBar: HTMLElement | null = null;
  let bestBarScore = Infinity;
  for (const el of root.querySelectorAll<HTMLElement>(FOCUSABLE)) {
    if (el === current || !visible(el)) continue;
    const r = el.getBoundingClientRect();
    const x = r.left + r.width / 2;
    const y = r.top + r.height / 2;
    const dx = x - fx;
    const dy = y - fy;
    const along = dir === "left" ? -dx : dir === "right" ? dx : dir === "up" ? -dy : dy;
    const across = dir === "left" || dir === "right" ? Math.abs(dy) : Math.abs(dx);
    if (along <= 4) continue;
    const score = along + across * 2.5;
    if (!inBar && el.closest(BAR)) {
      if (score < bestBarScore) {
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

// ---------- Gamepad polling ----------

// Standard mapping: 0 bottom, 1 right, 2 left, 3 top, 4 LB, 5 RB, 8 view/select, 9 start, 12-15 d-pad.
function buttonFor(a: Action, fam: Family): number[] {
  const nintendo = fam === "switch";
  switch (a) {
    case "confirm": return [nintendo ? 1 : 0];
    case "back": return [nintendo ? 0 : 1];
    case "options": return [3];
    case "menu": return [9];
    case "search": return [8];
    case "prev": return [4];
    case "next": return [5];
    case "up": return [12];
    case "down": return [13];
    case "left": return [14];
    case "right": return [15];
  }
}

const ALL: Action[] = ["up", "down", "left", "right", "confirm", "back", "options", "menu", "prev", "next", "search"];
const DIRS = new Set<Action>(["up", "down", "left", "right"]);
const held = new Map<Action, number>(); // action -> time of next repeat

function pressed(gp: Gamepad, a: Action, fam: Family): boolean {
  if (buttonFor(a, fam).some((i) => gp.buttons[i]?.pressed)) return true;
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
    pad.name = "";
    pad.active = false;
    document.body.classList.remove("pad");
  }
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
  const typing = e.target instanceof HTMLInputElement && e.target.type !== "checkbox";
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
