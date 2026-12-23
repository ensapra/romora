<script lang="ts">
  // One icon of the set in icons.ts, in the text's colour. It says nothing by itself: the control it
  // is in has the words, or an aria-label.
  import { ICONS, SOLID, type IconName } from "./icons";

  let { name, size = "18px", weight = 2, spin = false }: {
    name: IconName;
    size?: string;
    /** How thick the lines are, out of the 24 it is drawn in. */
    weight?: number;
    /** Turns round and round, while something is being fetched. */
    spin?: boolean;
  } = $props();
</script>

<svg class="icon" class:solid={SOLID.has(name)} class:spin viewBox="0 0 24 24" style:width={size} style:height={size} style:stroke-width={weight} aria-hidden="true">
  <path d={ICONS[name]} />
</svg>

<style>
  .icon { display: block; flex: none; fill: none; stroke: currentColor; stroke-linecap: round; stroke-linejoin: round; }
  .solid { fill: currentColor; stroke: none; }
  .spin { animation: spin 0.9s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spin { animation: none; } }
</style>
