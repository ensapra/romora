<script lang="ts">
  // The speed of the last few minutes as a graph, with the figures beside it: one compact strip,
  // like a game launcher's.
  import { GRAPH_SECONDS, speedHistory } from "$lib/state/downloadGraph.svelte";
  import { duration, formatBytes } from "$lib/utils/format";

  let { state, active, speed, left, eta }: {
    state: string;
    /** Something is downloading right now. */
    active: boolean;
    speed: number;
    /** Bytes still to come. */
    left: number;
    eta: number | null;
  } = $props();

  // A fixed second per step, so new data slides in on the right and old data leaves on the left at a
  // steady pace; scaled to its peak.
  const W = 600;
  const H = 92;
  const peak = $derived(Math.max(1, ...speedHistory.samples));
  const graph = $derived.by(() => {
    const s = speedHistory.samples;
    if (s.length < 2) return "";
    const x = (i: number) => (W - (s.length - 1 - i) * (W / (GRAPH_SECONDS - 1))).toFixed(1);
    const y = (v: number) => (H - (v / peak) * (H - 8)).toFixed(1);
    return `M${x(0)} ${H} ${s.map((v, i) => `L${x(i)} ${y(v)}`).join(" ")} L${W} ${H} Z`;
  });
  const figures = $derived([
    ["Speed", active ? `${formatBytes(speed)}/s` : "—"],
    ["Peak", speedHistory.samples.length ? `${formatBytes(peak)}/s` : "—"],
    ["Time left", active ? duration(eta) : "—"],
    ["To download", left > 0 ? formatBytes(left) : "—"],
  ]);
</script>

<div class="strip">
  <svg role="img" aria-label="Download speed over the last few minutes" viewBox="0 0 {W} {H}" preserveAspectRatio="none">
    <defs>
      <linearGradient id="speed-fill" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="var(--accent)" stop-opacity="0.45" />
        <stop offset="1" stop-color="var(--accent)" stop-opacity="0.02" />
      </linearGradient>
    </defs>
    {#if graph}<path d={graph} fill="url(#speed-fill)" stroke="var(--accent)" stroke-width="1.5" vector-effect="non-scaling-stroke" />{/if}
  </svg>
  <div class="figures">
    <strong class="state">{state}</strong>
    <dl>
      {#each figures as [name, value] (name)}<div><dd>{value}</dd><dt>{name}</dt></div>{/each}
    </dl>
  </div>
</div>

<style>
  .strip { display: flex; align-items: stretch; min-height: 92px; background: linear-gradient(to bottom, transparent, color-mix(in srgb, var(--accent) 5%, transparent)); }
  svg { flex: 1; min-width: 0; height: 92px; display: block; border-right: 1px solid var(--line); }
  .figures { flex: none; display: flex; flex-direction: column; justify-content: center; gap: 6px; padding: 10px 18px; }
  .state { font-size: var(--font-xs); letter-spacing: 0.1em; text-transform: uppercase; }
  dl { display: grid; grid-template-columns: repeat(4, auto); gap: 4px 22px; margin: 0; }
  dd { margin: 0; font-size: var(--font-body-sm); font-weight: 700; font-variant-numeric: tabular-nums; white-space: nowrap; }
  dt { font-size: var(--font-2xs); color: var(--muted); }
  @media (max-width: 700px) {
    .strip { flex-direction: column; }
    svg { height: 64px; border-right: 0; border-bottom: 1px solid var(--line); }
    .figures { padding: 10px 14px; }
    dl { grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 4px 10px; }
  }
</style>
