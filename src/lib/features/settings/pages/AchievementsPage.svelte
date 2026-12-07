<script lang="ts">
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import { prefs, setPref } from "$lib/state/prefs.svelte";
  import RetroAchievementsAccount from "../RetroAchievementsAccount.svelte";
</script>

<SettingGroup heading="RetroAchievements">
  <RetroAchievementsAccount />
  <Toggle checked={prefs.raSignedOutNote} onclick={() => setPref("raSignedOutNote", !prefs.raSignedOutNote)}>
    <span>Say when you're not signed in<span class="muted sub">Game info shows a short note instead of hiding achievements</span></span>
  </Toggle>
</SettingGroup>
