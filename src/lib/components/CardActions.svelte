<script lang="ts">
  // The mouse's shortcuts in a game card's corner: its info, and removing it, which asks first. The
  // controller never stops here: Y opens the info, which has both.
  import Icon from "$lib/ui/Icon.svelte";

  let { onInfo, onRemove, removeNote = "" }: {
    onInfo: () => void;
    /** Leave out when there is nothing to remove. */
    onRemove?: () => void;
    /** What removing keeps and what it deletes. */
    removeNote?: string;
  } = $props();
  let asking = $state(false);
</script>

<div class="card-actions">
  <button tabindex="-1" onclick={onInfo} title="Game info" aria-label="Game info"><Icon name="info" weight={1.8} /></button>
  {#if onRemove && asking}
    <button tabindex="-1" class="sure" title={removeNote} onclick={() => ((asking = false), onRemove())}>Remove</button>
    <button tabindex="-1" onclick={() => (asking = false)} aria-label="Keep"><Icon name="close" /></button>
  {:else if onRemove}
    <button tabindex="-1" class="remove" onclick={() => (asking = true)} title="Remove from this device" aria-label="Remove from this device"><Icon name="trash" weight={1.8} /></button>
  {/if}
</div>

<style>
  /* One dark backing for the whole strip, so no cover peeks through between the buttons. */
  .card-actions { display: flex; align-items: center; border-radius: var(--radius) 0 var(--radius-sm) 0; overflow: hidden; background: var(--scrim-ink); }
  button { display: block; padding: 7px; border: 0; background: transparent; color: var(--media-white); font-size: var(--font-caption); font-weight: 600; }
  button:hover { background: color-mix(in srgb, var(--media-white) 14%, transparent); }
  .remove { color: color-mix(in srgb, var(--danger) 75%, var(--media-white)); background: color-mix(in srgb, var(--danger) 22%, transparent); }
  .remove:hover { color: var(--media-white); background: color-mix(in srgb, var(--danger) 75%, var(--media-black)); }
  .sure, .sure:hover { padding: 7px 9px; background: var(--danger); }
</style>
