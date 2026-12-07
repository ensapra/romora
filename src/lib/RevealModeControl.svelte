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
<div class="setting-row">
  <span>{label}</span>
  <div class="segmented three" role="radiogroup" aria-label={label}>
    {#each modes as mode (mode.id)}
      <button role="radio" aria-checked={value === mode.id} class:on={value === mode.id} onclick={() => onchange(mode.id)}>{mode.label}</button>
    {/each}
  </div>
</div>
