// Controller-first input. Reads gamepads (and the keyboard, which behaves the same way),
// moves focus spatially and turns buttons into app actions.
import { prefs } from "./prefs.svelte";

export type Family = "xbox" | "playstation" | "switch";
export type Action = "up" | "down" | "left" | "right" | "confirm" | "back" | "options" | "menu" | "prev" | "next";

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

function defaultAction(a: Action) {
  const el = document.activeElement as HTMLElement | null;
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

const FOCUSABLE = 'button:not(:disabled), input:not(:disabled), a[href], [tabindex="0"]';

function scope(): ParentNode {
  const scopes = document.querySelectorAll("[data-nav-scope]");
  return scopes.length ? scopes[scopes.length - 1] : document;
}

function visible(el: Element) {
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
}

export function focusFirst(selector = FOCUSABLE) {
  const el = [...scope().querySelectorAll<HTMLElement>(selector)].find(visible);
  el?.focus();
}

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
  let best: HTMLElement | null = null;
  let bestScore = Infinity;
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
    if (score < bestScore) {
      bestScore = score;
      best = el;
    }
  }
  if (best) {
    best.focus({ preventScroll: true });
    best.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
  }
}

// ---------- Gamepad polling ----------

// Standard mapping: 0 bottom, 1 right, 2 left, 3 top, 4 LB, 5 RB, 9 start, 12-15 d-pad.
function buttonFor(a: Action, fam: Family): number[] {
  const nintendo = fam === "switch";
  switch (a) {
    case "confirm": return [nintendo ? 1 : 0];
    case "back": return [nintendo ? 0 : 1];
    case "options": return [3];
    case "menu": return [9];
    case "prev": return [4];
    case "next": return [5];
    case "up": return [12];
    case "down": return [13];
    case "left": return [14];
    case "right": return [15];
  }
}

const ALL: Action[] = ["up", "down", "left", "right", "confirm", "back", "options", "menu", "prev", "next"];
const DIRS = new Set<Action>(["up", "down", "left", "right"]);
const held = new Map<Action, number>(); // action -> time of next repeat

function pressed(gp: Gamepad, a: Action, fam: Family): boolean {
  if (buttonFor(a, fam).some((i) => gp.buttons[i]?.pressed)) return true;
  const [x = 0, y = 0] = gp.axes;
  const T = 0.55;
  return (a === "left" && x < -T) || (a === "right" && x > T) || (a === "up" && y < -T) || (a === "down" && y > T);
}

function poll(now: number) {
  const pads = navigator.getGamepads?.() ?? [];
  const gp = [...pads].find((p) => p && p.connected) ?? null;
  if (gp) {
    if (pad.name !== gp.id) {
      pad.name = gp.id;
      pad.detected = detect(gp.id);
    }
    const fam = family();
    for (const a of ALL) {
      if (pressed(gp, a, fam)) {
        const next = held.get(a);
        if (next === undefined) {
          pad.active = true;
          document.body.classList.add("pad");
          dispatch(a);
          held.set(a, now + 380);
        } else if (DIRS.has(a) && now >= next) {
          dispatch(a);
          held.set(a, now + 110);
        }
      } else {
        held.delete(a);
      }
    }
  } else if (pad.name) {
    pad.name = "";
    pad.active = false;
    document.body.classList.remove("pad");
  }
  requestAnimationFrame(poll);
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
};

function onKey(e: KeyboardEvent) {
  const typing = e.target instanceof HTMLInputElement && e.target.type !== "checkbox";
  const a = KEYS[e.key];
  if (!a) return;
  if (typing && (a === "left" || a === "right" || a === "options")) return;
  e.preventDefault();
  dispatch(a);
}

let started = false;

export function startInput() {
  if (started) return;
  started = true;
  window.addEventListener("keydown", onKey);
  // Mouse use hides controller hints again.
  window.addEventListener("mousemove", () => {
    if (pad.active && !pad.name) pad.active = false;
    document.body.classList.remove("pad");
  });
  window.addEventListener("gamepadconnected", (e) => {
    pad.name = e.gamepad.id;
    pad.detected = detect(e.gamepad.id);
    pad.active = true;
  });
  requestAnimationFrame(poll);
}
