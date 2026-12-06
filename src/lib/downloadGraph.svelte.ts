// Total download speed over the last few minutes, for the Downloads tab's graph. Sampled once a
// second while anything downloads, in memory only, so the graph keeps its history across tabs.
import { lib } from "./state.svelte";

/** How much history the graph shows, one sample a second. */
export const GRAPH_SECONDS = 180;

export const speedHistory = $state({ samples: [] as number[] });

if (typeof window !== "undefined") {
  setInterval(() => {
    const running = lib.jobs.filter((j) => j.status === "running");
    if (!running.length && !speedHistory.samples.some((s) => s > 0)) return;
    const next = [...speedHistory.samples, running.reduce((n, j) => n + j.speed, 0)];
    speedHistory.samples = next.length > GRAPH_SECONDS ? next.slice(next.length - GRAPH_SECONDS) : next;
  }, 1000);
}
