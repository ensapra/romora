// What a controller's buttons and sticks mean. Pure: input/start.ts reads the real controllers
// and passes them through here, so all of this is tested without one (pads.test.ts).

export type Family = "xbox" | "playstation" | "switch";
export type Direction = "up" | "down" | "left" | "right";
export type Action =
  | Direction
  | "confirm" | "back" | "options" | "secondary"
  | "menu" | "search"
  | "prev" | "next" // the bumpers
  | "pagePrev" | "pageNext" // the triggers
  | "notice" | "refresh";

export const DIRECTIONS: readonly Direction[] = ["up", "down", "left", "right"];
export const isDirection = (a: Action): a is Direction => (DIRECTIONS as readonly string[]).includes(a);

/** Which controller an id looks like, for the button pictures. */
export function detectFamily(id: string): Family {
  const s = id.toLowerCase();
  // Xbox first: its pads are called "Xbox Wireless Controller", which the PlayStation test below
  // would otherwise match (Sony's pads report "Wireless Controller" alone).
  if (/045e|xbox|xinput/.test(s)) return "xbox";
  if (/054c|dualshock|dualsense|wireless controller|playstation|ps4|ps5/.test(s)) return "playstation";
  if (/057e|pro controller|joy-con|nintendo|switch/.test(s)) return "switch";
  return "xbox";
}

/** Button index → action, in the browser's standard mapping. By position, so X and Y are the same
 * two places on every controller. `refresh` has no button of its own: see Shell.svelte. */
const BUTTONS: [index: number, action: Action][] = [
  [0, "confirm"], [1, "back"], [2, "secondary"], [3, "options"],
  [4, "prev"], [5, "next"], [6, "pagePrev"], [7, "pageNext"],
  [8, "search"], [9, "menu"], [11, "notice"],
  [12, "up"], [13, "down"], [14, "left"], [15, "right"],
];

export interface PadLike {
  readonly axes: readonly number[];
  readonly buttons: readonly { readonly pressed: boolean; readonly value: number }[];
}

// The left stick starts moving at ENGAGE and stops at RELEASE: a stick resting near one threshold
// would otherwise flicker between moving and not. To change direction the other axis must clearly win.
const ENGAGE = 0.55;
const RELEASE = 0.35;
const TURN = 1.25;

/** The way the left stick points, or null; `last` is what it said before. */
export function stickDirection(x: number, y: number, last: Direction | null): Direction | null {
  if (Math.hypot(x, y) < (last ? RELEASE : ENGAGE)) return null;
  const sideways: Direction = x < 0 ? "left" : "right";
  const upright: Direction = y < 0 ? "up" : "down";
  if (last === sideways) return Math.abs(y) > Math.abs(x) * TURN ? upright : last;
  if (last === upright) return Math.abs(x) > Math.abs(y) * TURN ? sideways : last;
  return Math.abs(x) > Math.abs(y) ? sideways : upright;
}

/** Nintendo's A and B sit the other way around: which of the two an action is on, or the reverse. */
export const swapFace = (action: Action, family: Family): Action =>
  family !== "switch" ? action : action === "confirm" ? "back" : action === "back" ? "confirm" : action;

/** Everything held on one controller now. */
export function heldActions(pad: PadLike, family: Family, stick: Direction | null): Set<Action> {
  const held = new Set<Action>();
  for (const [index, action] of BUTTONS) {
    const b = pad.buttons[index];
    // Triggers report how far they are pulled, and not always `pressed`.
    if (!b?.pressed && !(b?.value > 0.5)) continue;
    held.add(swapFace(action, family));
  }
  if (stick) held.add(stick);
  return held;
}

/** How far the right stick scrolls this frame, in pixels: slow near the centre, fast at the edge. */
export function stickScroll(axis: number, elapsedMs: number): number {
  const past = Math.abs(axis) - 0.2;
  return past <= 0 ? 0 : Math.sign(axis) * (past / 0.8) ** 1.6 * 1.6 * elapsedMs;
}

/** The wait before a held direction moves again: a pause so one press is one step, then faster and faster. */
export function repeatDelay(repeats: number): number {
  return repeats === 0 ? 360 : Math.max(45, 125 * 0.88 ** (repeats - 1));
}
