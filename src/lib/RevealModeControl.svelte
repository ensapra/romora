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
  /* One line, like the other Appearance rows: label, then the choice. */
  .control { display: grid; grid-template-columns: minmax(0, 1fr) var(--control-w, 300px); align-items: center; gap: 12px; min-height: 48px; padding: 5px 5px 5px 14px; background: var(--surface); border-radius: 10px; }
  .control > span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .segmented { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 4px; }
  button { border: 0; border-radius: 9px; padding: 7px 4px; background: transparent; color: var(--muted); font: inherit; font-size: 0.88rem; font-weight: 600; white-space: nowrap; }
  button.on { background: var(--surface-2); color: var(--text); }
  button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  @media (max-width: 600px) {
    .control { gap: 8px; }
    .control > span { font-size: 0.92rem; }
    button { min-height: 40px; padding-inline: 2px; font-size: 0.8rem; }
  }
</style>
