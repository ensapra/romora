<script lang="ts">
  // Progress as a ring, for where a bar has no room (a cover being downloaded).
  let { value }: { /** 0 to 1. */ value: number } = $props();
  const R = 26;
  const C = 2 * Math.PI * R;
</script>

<svg viewBox="0 0 64 64" aria-hidden="true">
  <circle cx="32" cy="32" r={R} class="track" />
  <circle cx="32" cy="32" r={R} class="value" stroke-dasharray={C} stroke-dashoffset={C * (1 - value)} />
</svg>

<style>
  svg { display: block; width: 64px; height: 64px; transform: rotate(-90deg); filter: drop-shadow(0 2px 8px color-mix(in srgb, var(--media-black) 50%, transparent)); }
  circle { fill: none; stroke-width: 5; }
  .track { stroke: color-mix(in srgb, var(--scrim-ink) 55%, transparent); }
  .value { stroke: var(--accent); stroke-linecap: round; transition: stroke-dashoffset 0.25s linear; }
</style>
