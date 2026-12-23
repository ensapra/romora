<script lang="ts">
  // What a screen or a list says when it has nothing to show, and the one thing to do about it.
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";
  import type { IconName } from "./icons";

  let { icon, title, error, text, children }: {
    icon?: IconName;
    title?: string;
    /** What went wrong, when that is why it is empty. */
    error?: string;
    text?: string;
    /** A button that helps. */
    children?: Snippet;
  } = $props();
</script>

<div class="empty">
  {#if icon}<span class="icon"><Icon name={icon} size="40px" weight={1.8} /></span>{/if}
  {#if title}<h2>{title}</h2>{/if}
  {#if error}<p class="error">{error}</p>{/if}
  {#if text}<p class="muted">{text}</p>{/if}
  {@render children?.()}
</div>

<style>
  .empty { display: flex; flex-direction: column; align-items: center; gap: 12px; max-width: 480px; margin: 0 auto; padding: 64px 16px; text-align: center; }
  .icon { color: var(--faint); }
  h2 { margin: 0; font-size: var(--font-title); }
  p { margin: 0; overflow-wrap: anywhere; }
</style>
