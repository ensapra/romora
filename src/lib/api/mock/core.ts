// How the preview's pretend backend answers: events, and a pause so loading states can be seen.

type Listener = (payload: any) => void;
const listeners: Record<string, Set<Listener>> = {};
export const emit = (event: string, payload: unknown) => listeners[event]?.forEach((l) => l(payload));
export function on(event: string, cb: Listener): () => void {
  (listeners[event] ??= new Set()).add(cb);
  return () => listeners[event].delete(cb);
}
export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
export const DAY = 86_400;
export const now = Math.floor(Date.now() / 1000);
export const day = (n: number) => new Date(Date.now() - n * 86_400_000).toISOString().slice(0, 10);

/** What a part answers for a command it does not know. */
export const NOT_MINE = Symbol("not mine");
