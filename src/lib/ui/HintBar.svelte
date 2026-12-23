<script lang="ts">
  // What each button does right now, along the foot of the screen, over whatever is open. Only while
  // a controller or the keyboard is in use. What it says comes from input/hints.svelte.ts.
  import { fly } from "svelte/transition";
  import Glyph, { KEY_NAMES } from "./Glyph.svelte";
  import { hints } from "$lib/input/hints.svelte";
  import { input } from "$lib/input/input.svelte";

  const shown = $derived(input.mode === "keyboard" ? hints.list.filter((h) => h.buttons.every((b) => KEY_NAMES[b])) : hints.list);
  const open = $derived(input.mode !== "pointer" && shown.length > 0);

  // The screen under it keeps its last row clear (--hints in app.css).
  $effect(() => {
    document.body.classList.toggle("hints", open);
    return () => document.body.classList.remove("hints");
  });
</script>

{#if open}
  <div class="hint-bar" aria-hidden="true" transition:fly={{ y: 16, duration: 160 }}>
    {#each shown as h (h.buttons[0])}
      <span class="hint">
        {#each h.buttons as b (b)}<Glyph action={b} />{/each}
        {h.label}
      </span>
    {/each}
  </div>
{/if}

<style>
  .hint-bar {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 60;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 20px;
    height: calc(var(--hints-height) + var(--safe-bottom));
    padding: 0 calc(28px + var(--safe-right)) var(--safe-bottom) calc(28px + var(--safe-left));
    background: linear-gradient(to top, var(--bg) 45%, transparent);
    font-size: var(--font-small);
    font-weight: 500;
    color: var(--text-2);
    pointer-events: none;
    overflow: hidden;
  }
  .hint {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  /* What the focused item does comes first in the list and must stay readable on a small screen. */
  @media (max-width: 800px) {
    .hint-bar { justify-content: flex-start; gap: 14px; padding-inline: 14px; font-size: var(--font-caption); }
  }
  /* Phones: above the bar of tabs, unless something covers that. */
  @media (max-width: 600px) {
    :global(body:not(:has([data-nav-scope]))) .hint-bar { bottom: calc(64px + var(--safe-bottom)); height: 40px; padding-bottom: 0; }
  }
</style>
