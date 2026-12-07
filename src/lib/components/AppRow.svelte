<script lang="ts">
  // The one row layout for a game, port or emulator in a list (ways to play, the play picker,
  // search): its AppThumb picture, the title, a muted detail line and an optional note below,
  // then anything trailing. The caller owns the row's shell (button, list item, outline).
  import type { Snippet } from "svelte";
  import type { StoreItem } from "$lib/api/api";
  import AppThumb from "./AppThumb.svelte";

  let {
    item,
    cover = null,
    title,
    lead,
    detail,
    note,
    children,
  }: {
    item?: StoreItem;
    cover?: string | null;
    title: string;
    /** Before the picture, such as a radio dot. */
    lead?: Snippet;
    /** The muted line under the title. */
    detail?: Snippet;
    /** A line under the detail, such as a save warning. */
    note?: Snippet;
    /** Trailing content, such as a badge or a button. */
    children?: Snippet;
  } = $props();
</script>

<span class="app-row">
  {@render lead?.()}
  <AppThumb {item} {cover} name={title} />
  <span class="text">
    <strong>{title}</strong>
    {#if detail}<span class="muted line">{@render detail()}</span>{/if}
    {@render note?.()}
  </span>
  {@render children?.()}
</span>

<style>
  .app-row {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: 1;
    min-width: 0;
  }
  .text {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    font-size: var(--font-small);
    text-align: left;
  }
  .text strong {
    font-size: var(--font-body-sm);
  }
  .text strong,
  .line {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .line :global(em) {
    font-style: normal;
    color: var(--accent);
    font-weight: 600;
  }
</style>
