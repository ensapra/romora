<script lang="ts">
  import ChoiceControl from "$lib/ui/ChoiceControl.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import type { RevealMode } from "$lib/state/prefs.svelte";
  let { label, value, onchange }: { label: string; value: RevealMode; onchange: (value: RevealMode) => void } = $props();
  const modes: { id: RevealMode; label: string }[] = [
    { id: "never", label: "No" },
    { id: "hover", label: "On hover" },
    { id: "always", label: "Always" },
  ];
</script>

<!-- Same row and segmented look as the other Appearance settings. -->
<SettingRow>
  {#snippet caption()}<span>{label}</span>{/snippet}
  <ChoiceControl {label} options={modes} {value} {onchange} />
</SettingRow>
