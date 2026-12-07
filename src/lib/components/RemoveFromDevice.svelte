<script lang="ts">
  // "Remove from device" for info windows: a red button that always asks first, in place. Asking
  // puts Keep where Remove was, so a double click never removes.
  let { name, note, busy = false, onRemove }: { name: string; note: string; busy?: boolean; onRemove: () => void } = $props();
  let asking = $state(false);
</script>

<div class="remove-row" class:asking>
  {#if asking}
    <span class="small" title="Remove {name} from this device? {note}">Remove from this device? {note}</span>
    <button class="btn compact-btn remove-device" onclick={() => ((asking = false), onRemove())}>Remove</button>
    <button class="btn compact-btn" onclick={() => (asking = false)}>Keep</button>
  {:else}
    <button class="btn compact-btn remove-device" disabled={busy} onclick={() => (asking = true)} title="Remove {name} from this device">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" /></svg>
      {busy ? "Removing…" : "Remove"}
    </button>
  {/if}
</div>

<style>
  .remove-row { display: flex; align-items: center; justify-content: flex-end; gap: 8px; margin-left: auto; min-width: 0; }
  .small { font-size: var(--font-small); color: var(--text-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .compact-btn { gap: 6px; padding: 6px 12px; font-size: var(--font-small); flex: none; }
  .remove-device { background: var(--danger); color: var(--media-white); border-color: var(--danger); }
  .remove-device:hover { filter: brightness(1.1); }
  .remove-device svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
</style>
