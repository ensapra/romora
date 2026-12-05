<script lang="ts">
  import type { RevealMode } from "./prefs.svelte";
  let { label, value, onchange }: { label: string; value: RevealMode; onchange: (value: RevealMode) => void } = $props();
  const modes: { id: RevealMode; label: string }[] = [
    { id: "never", label: "No" },
    { id: "hover", label: "On Hover" },
    { id: "always", label: "Always" },
  ];
</script>

<div class="control">
  <p class="muted small">{label}</p>
  <div class="segmented three" role="radiogroup" aria-label={label}>
    {#each modes as mode (mode.id)}
      <button role="radio" aria-checked={value === mode.id} class:on={value === mode.id} onclick={() => onchange(mode.id)}>{mode.label}</button>
    {/each}
  </div>
</div>

<style>
  .control { display: grid; grid-template-columns: minmax(100px, 1fr) minmax(0, 240px); align-items: center; gap: 12px; }
  p { margin: 0; }
  .segmented { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 4px; }
  button { border: 0; border-radius: 8px; padding: 9px 6px; background: var(--surface); color: var(--muted); font: inherit; font-size: 0.85rem; white-space: nowrap; }
  button.on { background: var(--accent); color: var(--accent-ink); }
  button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  @media (max-width: 400px) {
    .control { grid-template-columns: minmax(80px, 1fr) minmax(0, 180px); gap: 8px; }
    .segmented { grid-template-columns: 0.7fr 1.2fr 1fr; gap: 2px; }
    button { padding-inline: 3px; font-size: 0.78rem; }
  }
</style>
