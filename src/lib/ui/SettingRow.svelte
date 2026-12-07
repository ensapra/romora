<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";

  type Props = Omit<HTMLAttributes<HTMLDivElement>, "children"> & {
    caption: Snippet;
    controlId?: string;
    children: Snippet;
  };
  let { caption, controlId, children, class: className = "", ...attributes }: Props = $props();
</script>

<div {...attributes} class="setting-row {className}">
  {#if controlId}
    <label class="setting-label" for={controlId}>{@render caption()}</label>
  {:else}
    <div class="setting-label">{@render caption()}</div>
  {/if}
  <div class="setting-control">{@render children()}</div>
</div>
