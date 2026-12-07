<script lang="ts">
  import type { RevealMode } from "./prefs.svelte";
  let { label, value, onchange }: { label: string; value: RevealMode; onchange: (value: RevealMode) => void } = $props();
  const modes: { id: RevealMode; label: string }[] = [
    { id: "never", label: "No" },
    { id: "hover", label: "On hover" },
    { id: "always", label: "Always" },
  ];
</script>

<!-- Same row and segmented look as the other Appearance settings. -->
<div class="control">
  <span>{label}</span>
  <div class="segmented" role="radiogroup" aria-label={label}>
    {#each modes as mode (mode.id)}
      <button role="radio" aria-checked={value === mode.id} class:on={value === mode.id} onclick={() => onchange(mode.id)}>{mode.label}</button>
    {/each}
  </div>
</div>

<style>
  .control { display: grid; grid-template-columns: minmax(100px, 1fr) auto; align-items: center; gap: 12px; }
  .segmented { display: inline-grid; grid-auto-flow: column; grid-auto-columns: minmax(64px, auto); justify-self: end; gap: 4px; padding: 4px; background: var(--surface); border-radius: 12px; }
  button { border: 0; border-radius: 9px; padding: 6px 12px; background: transparent; color: var(--muted); font: inherit; font-size: 0.88rem; font-weight: 600; white-space: nowrap; }
  button.on { background: var(--surface-2); color: var(--text); }
  button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  @media (max-width: 600px) {
    .control { grid-template-columns: minmax(0, 1fr); gap: 8px; }
    .segmented { justify-self: stretch; grid-auto-columns: minmax(0, 1fr); }
    button { min-height: 36px; padding: 4px 8px; }
  }
</style>
