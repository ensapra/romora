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
      <span class="hint" class:known={h.label === "Refresh"}>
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
    /* As much air as there is room for: a small window needs it for the hints themselves. */
    gap: clamp(16px, 5vw - 24px, 28px);
    /* The hints sit in the lower part, on the screen's own colour; it fades out above them. */
    --row: var(--hints-height);
    --fade: 20px;
    --foot: var(--safe-bottom);
    height: calc(var(--row) + var(--fade) + var(--foot));
    padding: var(--fade) calc(28px + var(--safe-right)) var(--foot) calc(28px + var(--safe-left));
    background: linear-gradient(
      to top,
      var(--bg) calc(var(--foot) + var(--row) * 0.7),
      color-mix(in srgb, var(--bg) 80%, transparent) calc(var(--foot) + var(--row) * 0.9),
      color-mix(in srgb, var(--bg) 30%, transparent) calc(var(--foot) + var(--row) + var(--fade) * 0.4),
      transparent
    );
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
  /* On a handheld the top bar's Refresh is enough: the others get the room. */
  @media (max-width: 1000px) { .known { display: none; } }
  /* What the focused item does comes first in the list and must stay readable on a small screen. */
  @media (max-width: 800px) {
    .hint-bar { justify-content: flex-start; gap: clamp(14px, 4vw - 6px, 22px); padding-inline: 20px; font-size: var(--font-caption); }
  }
  /* Phones: above the bar of tabs, unless something covers that. */
  @media (max-width: 600px) {
    :global(body:not(:has([data-nav-scope]))) .hint-bar { bottom: calc(64px + var(--safe-bottom)); --row: 40px; --foot: 0px; }
  }
</style>
