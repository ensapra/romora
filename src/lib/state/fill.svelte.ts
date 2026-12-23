import { installStage } from "./installs.svelte";
import { lib } from "./state.svelte";

/**
 * The one animated install fill per game: the red, green and blue levels eased towards the
 * install's real progress, plus the wave phase. The cover and the options panel both read this,
 * so they always show the same thing at the same moment.
 */
export type Fill = { r: number; g: number; b: number };

export const fill = $state({ levels: {} as Record<string, Fill>, phase: 0 });

const watched = new Map<string, number>();
/** What a game already had when its install started; those channels stay full, so only the
 * missing steps fill (e.g. installing a port for a game that is already here keeps red). */
const floors = new Map<string, Fill>();

/** The channels a game already has: red the game itself, green its way to play, blue its save. */
export function doneChannels(id: string): Fill {
  const here = !!lib.games.find((g) => g.id === id)?.downloaded;
  return { r: here ? 1 : 0, g: here && lib.setups[id]?.installed ? 1 : 0, b: here && !lib.saveIssues[id] ? 1 : 0 };
}
let frame = 0;
let last = 0;

function step(now: number) {
  const dt = Math.min(64, now - last);
  last = now;
  const k = 1 - Math.exp(-dt / 220);
  fill.phase = (fill.phase + dt / 520) % (Math.PI * 2);
  let active = false;
  for (const id of watched.keys()) {
    const s = installStage(id);
    if (!s) {
      if (fill.levels[id]) delete fill.levels[id];
      floors.delete(id);
      continue;
    }
    active = true;
    let floor = floors.get(id);
    if (!floor) floors.set(id, (floor = doneChannels(id)));
    const cur = fill.levels[id] ?? floor;
    const to = { r: Math.max(floor.r, s.red), g: Math.max(floor.g, s.green), b: Math.max(floor.b, s.blue) };
    fill.levels[id] = { r: cur.r + (to.r - cur.r) * k, g: cur.g + (to.g - cur.g) * k, b: cur.b + (to.b - cur.b) * k };
  }
  frame = active ? requestAnimationFrame(step) : 0;
}

/** Keeps a game's fill animating while anything shows it; call from an `$effect` that reads
 * the game's stage, so it restarts when an install begins. Returns the stop function. */
export function watchFill(id: string): () => void {
  watched.set(id, (watched.get(id) ?? 0) + 1);
  if (!frame) {
    last = performance.now();
    frame = requestAnimationFrame(step);
  }
  return () => {
    const n = (watched.get(id) ?? 1) - 1;
    if (n > 0) watched.set(id, n);
    else watched.delete(id);
  };
}

export function fillOf(id: string): Fill {
  return fill.levels[id] ?? floors.get(id) ?? doneChannels(id);
}
