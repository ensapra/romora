<script lang="ts">
  import { prefs } from "$lib/state/prefs.svelte";

  /** Rows of placeholder covers shown before the games load, in the size and shape from Settings. */
  let { rows = 2 }: { rows?: number } = $props();
</script>

<div
  class="grid-skeleton"
  aria-hidden="true"
  style:--per-row={prefs.perRow}
  style:--art-ratio={prefs.homeArtShape === "square" ? "1 / 1" : "3 / 4"}
>
  {#each Array(prefs.perRow * rows) as _}<div class="skeleton"></div>{/each}
</div>

<style>
  /* Same columns and gaps as GameGrid, so nothing jumps when the real covers arrive. */
  .grid-skeleton {
    display: grid;
    grid-template-columns: repeat(var(--per-row, 6), minmax(0, 1fr));
    gap: 22px 18px;
  }
  .skeleton {
    aspect-ratio: var(--art-ratio);
    border-radius: var(--radius);
    background: var(--surface);
    animation: breathe 1.6s ease-in-out infinite;
  }
  @keyframes breathe { 50% { opacity: 0.55; } }
  @media (max-width: 600px) { .grid-skeleton { gap: 16px 12px; } }
  @media (prefers-reduced-motion: reduce) { .skeleton { animation: none; } }
</style>
