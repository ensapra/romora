import { installStage } from "./state.svelte";

/**
 * The one animated install fill per game: the red, green and blue levels eased towards the
 * install's real progress, plus the wave phase. The cover and the options panel both read this,
 * so they always show the same thing at the same moment.
 */
export type Fill = { r: number; g: number; b: number };
const EMPTY: Fill = { r: 0, g: 0, b: 0 };

export const fill = $state({ levels: {} as Record<string, Fill>, phase: 0 });

const watched = new Map<string, number>();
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
      continue;
    }
    active = true;
    const cur = fill.levels[id] ?? EMPTY;
    fill.levels[id] = { r: cur.r + (s.red - cur.r) * k, g: cur.g + (s.green - cur.g) * k, b: cur.b + (s.blue - cur.b) * k };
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
  return fill.levels[id] ?? EMPTY;
}
