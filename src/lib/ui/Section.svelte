<script lang="ts">
  // A titled part of a list screen: its heading with how many it holds, then its content. The
  // triggers (LT/RT) jump from one to the next.
  import type { Snippet } from "svelte";

  let { title, count, level = 3, class: extra = "", id, actions, children }: {
    title: string;
    count?: number;
    level?: 2 | 3;
    class?: string;
    id?: string;
    /** Buttons at the end of the heading. */
    actions?: Snippet;
    children: Snippet;
  } = $props();
</script>

<section class="section {extra}" {id} data-nav-section aria-label={title}>
  <div class="head">
    <svelte:element this={`h${level}`} class="section-title">{title}{#if count !== undefined}{" "}<span class="count">{count}</span>{/if}</svelte:element>
    {@render actions?.()}
  </div>
  {@render children()}
</section>

<style>
  .section { margin-bottom: 30px; scroll-margin-top: calc(var(--titlebar, 0px) + 64px); }
  :global(.folder-grid) + .section { margin-top: 34px; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 10px; }
  .head .section-title { margin: 0; }
</style>
