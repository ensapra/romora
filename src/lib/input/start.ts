// Runs the input: reads every controller each frame and listens to the keyboard, and turns both
// into the same actions (controls.svelte.ts). Started once, by the page.
import { onAndroidBack } from "$lib/platform/lifecycle";
import { platformReady } from "$lib/platform/platform.svelte";
import { act, isTextField, takesText } from "./controls.svelte";
import { copies } from "./copies";
import { scope, scroller } from "./focus";
import { feelOn } from "./haptics";
import { refreshHints } from "./hints.svelte";
import { familyOf, input, setMode } from "./input.svelte";
import { keepTabInside } from "./layer";
import { noteFocus, watchFocus } from "./memory";
import { detectFamily, heldActions, isDirection, repeatDelay, stickDirection, stickScroll, type Action, type Direction, type Family } from "./pads";

/** Only react while Romora is the window in front, so input meant for a running game is ignored. */
const inFront = () => !document.hidden && document.hasFocus();

// ---------- Controllers ----------

/** One connected controller. Each is read on its own, so two at once never mix up what is held. */
interface PadState {
  id: string;
  detected: Family;
  stick: Direction | null;
  /** What it holds: when that acts again, and how often it has. Infinity: not until let go. */
  held: Map<Action, { next: number; repeats: number }>;
}
const pads = new Map<number, PadState>();

function usePad(gp: Gamepad) {
  input.padName = gp.id;
  input.detected = detectFamily(gp.id);
  setMode("pad");
  feelOn(gp);
}

function letGo(pad: PadState, action: Action, now: number) {
  pad.held.delete(action);
  copies.padUp(action, familyOf(pad.detected), now);
}

function readPad(gp: Gamepad, now: number, elapsed: number) {
  let state = pads.get(gp.index);
  if (state?.id !== gp.id) {
    state = { id: gp.id, detected: detectFamily(gp.id), stick: null, held: new Map() };
    pads.set(gp.index, state);
    if (!input.padName) [input.padName, input.detected] = [gp.id, state.detected];
  }
  const [x = 0, y = 0, , ry = 0] = gp.axes;
  state.stick = stickDirection(x, y, state.stick);
  const family = familyOf(state.detected);
  const down = heldActions(gp, family, state.stick);
  for (const a of state.held.keys()) if (!down.has(a)) letGo(state, a, now);
  for (const a of down) {
    copies.padDown(a, family);
    const held = state.held.get(a);
    if (!inFront()) {
      // A game or another app is in front: what is held now does nothing until it is pressed again.
      state.held.set(a, { next: Infinity, repeats: 0 });
    } else if (!held) {
      usePad(gp);
      state.held.set(a, { next: now + repeatDelay(0), repeats: 0 });
      if (!copies.ofKey(a, family, now)) act(a);
    } else if (isDirection(a) && now >= held.next) {
      held.repeats++;
      held.next = now + repeatDelay(held.repeats);
      act(a, held.repeats);
    }
  }
  const by = inFront() ? stickScroll(ry, elapsed) : 0;
  if (by) {
    setMode("pad");
    scroller().scrollBy({ top: by, behavior: "instant" });
  }
}

let frame = 0;
let lastFrame = 0;
let lastHints = 0;

function poll(now: number) {
  const connected = (navigator.getGamepads?.() ?? []).filter((p): p is Gamepad => !!p?.connected);
  for (const gp of connected) readPad(gp, now, Math.min(50, now - lastFrame));
  for (const index of pads.keys()) {
    if (connected.some((p) => p.index === index)) continue;
    // Unplugged, perhaps while a button was down.
    const gone = pads.get(index)!;
    for (const a of gone.held.keys()) letGo(gone, a, now);
    pads.delete(index);
    if (gone.id !== input.padName || connected.some((p) => p.id === gone.id)) continue;
    input.padName = connected[0]?.id ?? "";
    if (connected[0]) input.detected = detectFamily(connected[0].id);
    feelOn(connected[0] ?? null);
    if (!connected.length && input.mode === "pad") setMode("pointer");
  }
  if (input.mode !== "pointer") {
    watchFocus(now);
    if (now - lastHints > 100) {
      lastHints = now;
      refreshHints();
    }
  }
  lastFrame = now;
  frame = requestAnimationFrame(poll);
}

// ---------- Keyboard ----------

const KEYS: Record<string, Action> = {
  ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right",
  Escape: "back", i: "options", x: "secondary",
  PageUp: "prev", PageDown: "next",
};

function actionOf(e: KeyboardEvent): Action | null {
  const ctrl = e.ctrlKey || e.metaKey;
  const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (ctrl && !e.altKey && key === "k") return "search";
  // The webview would reload the whole app, and lose what it is doing.
  if (e.key === "F5" || (ctrl && !e.altKey && key === "r")) return "refresh";
  if (ctrl || e.altKey) return null;
  if (e.shiftKey && (key === "PageUp" || key === "PageDown")) return key === "PageUp" ? "pagePrev" : "pageNext";
  if (key === "/") return "search";
  return KEYS[key] ?? null;
}

function onKey(e: KeyboardEvent) {
  const pressed: Action | undefined = e.key === "Enter" || e.key === " " ? "confirm" : KEYS[e.key];
  if (pressed && input.padName && copies.ofPad(pressed, performance.now(), 150)) {
    e.preventDefault();
    return;
  }
  if (e.key === "Tab") {
    setMode("keyboard");
    if (keepTabInside(scope(), e.shiftKey)) e.preventDefault();
    return;
  }
  if (pressed) copies.key(pressed, performance.now());
  const action = actionOf(e);
  if (!action) return;
  const shortcut = action === "search" && e.key !== "/";
  if (action !== "refresh" && !shortcut) {
    // Letters in a layer that is typed in (Search, with a result in focus) are for its text.
    if (e.key.length === 1 && takesText()) return;
    // Keys that edit text do that; in a box of several lines only Esc leaves.
    if (isTextField(e.target) && (e.target instanceof HTMLTextAreaElement ? action !== "back" : !["up", "down", "back"].includes(action))) return;
    // A list opens and moves with its own keys.
    if (e.target instanceof HTMLSelectElement && action !== "back" && action !== "prev" && action !== "next") return;
  }
  e.preventDefault();
  if (!shortcut && action !== "refresh" && (action !== "back" || input.mode === "keyboard")) setMode("keyboard");
  act(action, e.repeat && isDirection(action) ? 3 : 0);
}

// ---------- Starting ----------

/** Starts reading input; returns how to stop. */
export function startInput(): () => void {
  let disposed = false;
  let stop: (() => void) | undefined;
  void platformReady()
    .then(() => {
      if (disposed) return;
      const events = new AbortController();
      const on = <K extends keyof WindowEventMap>(name: K, run: (e: WindowEventMap[K]) => void) => window.addEventListener(name, run, { signal: events.signal });
      on("keydown", onKey);
      on("focusin", (e) => {
        noteFocus(e);
        if (input.mode !== "pointer") refreshHints();
      });
      // The browser also reports a still mouse when the page moves under it: only a real move counts.
      on("mousemove", (e) => {
        if (e.movementX || e.movementY) setMode("pointer");
      });
      on("pointerdown", () => setMode("pointer"));
      on("gamepadconnected", (e) => usePad(e.gamepad));
      frame = requestAnimationFrame(poll);
      const stopBack = onAndroidBack(() => {
        // Android's back button and gesture; a controller's B can arrive as one too.
        if (!copies.ofPad("back", performance.now(), 300)) act("back");
      });
      stop = () => {
        events.abort();
        cancelAnimationFrame(frame);
        pads.clear();
        copies.clear();
        setMode("pointer");
        stopBack();
      };
    })
    // The layout says why the platform couldn't be told, and offers to try again.
    .catch(() => {});
  return () => {
    disposed = true;
    stop?.();
  };
}
