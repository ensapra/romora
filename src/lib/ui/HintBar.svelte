<script lang="ts">
  import Glyph from "./Glyph.svelte";
  import { pad } from "$lib/state/gamepad.svelte";

  type Hint = { action: "confirm" | "back" | "options" | "menu" | "prev" | "next" | "search"; label: string };
  let { hints }: { hints: Hint[] } = $props();
</script>

{#if pad.active}
  <div class="bar" aria-hidden="true">
    {#each hints as h (h.action)}
      <span class="hint"><Glyph action={h.action} /> {h.label}</span>
    {/each}
  </div>
{/if}

<style>
  .bar {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 10px 22px;
    padding: 12px 28px;
    background: linear-gradient(to top, var(--bg) 60%, transparent);
    font-size: var(--font-small);
    color: var(--muted);
    z-index: 5;
    pointer-events: none;
  }
  .hint {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
</style>
