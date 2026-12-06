<script lang="ts">
  // "Remove from device" for info windows: always asks first, in place.
  let { name, note, busy = false, onRemove }: { name: string; note: string; busy?: boolean; onRemove: () => void } = $props();
  let asking = $state(false);
</script>

<div class="remove-row" class:asking>
  {#if asking}
    <span class="small">Remove {name} from this device? {note}</span>
    <div class="remove-actions">
      <button class="btn mini-btn" onclick={() => (asking = false)}>Keep</button>
      <button class="btn mini-btn remove-device" onclick={() => ((asking = false), onRemove())}>Remove</button>
    </div>
  {:else}
    <button class="btn ghost mini-btn remove-ask" disabled={busy} onclick={() => (asking = true)}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" /></svg>
      {busy ? "Removing…" : "Remove from device"}
    </button>
  {/if}
</div>

<style>
  .remove-row { display: flex; align-items: center; justify-content: flex-end; flex-wrap: wrap; gap: 8px 12px; }
  .remove-row.asking { justify-content: space-between; padding: 10px 12px; border-radius: 12px; background: color-mix(in srgb, var(--danger) 12%, var(--surface-2)); }
  .small { font-size: 0.85rem; }
  .remove-actions { display: flex; gap: 8px; margin-left: auto; }
  .mini-btn { padding: 6px 12px; font-size: 0.85rem; }
  .remove-ask { gap: 6px; color: var(--muted); }
  .remove-ask:hover { color: var(--danger); }
  .remove-ask svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .remove-device { background: var(--danger); color: #fff; border-color: var(--danger); }
</style>
