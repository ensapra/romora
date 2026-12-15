<script lang="ts">
  import ChoiceControl from "$lib/ui/ChoiceControl.svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import { github } from "$lib/state/github.svelte";
  import { setConfigSync, setSyncEnabled, sync } from "$lib/state/settingsSync.svelte";
  import GithubAccount from "../GithubAccount.svelte";
  import SyncSettings from "../SyncSettings.svelte";

  const syncOptions = [
    { id: "all", label: "Everything" },
    { id: "romora", label: "Romora only" },
    { id: "none", label: "Nothing" },
  ];
  const syncChoice = $derived(!sync.enabled ? "none" : sync.configs ? "all" : "romora");

  function choose(value: string) {
    if (value !== "none") setConfigSync(value === "all");
    setSyncEnabled(value !== "none");
  }
</script>

<SettingGroup heading="GitHub">
  <GithubAccount />
  {#if github.login}
    <SettingRow>
      {#snippet caption()}<span>What to sync</span>{/snippet}
      <ChoiceControl label="What to sync" options={syncOptions} value={syncChoice} onchange={choose} />
    </SettingRow>
  {/if}
  <SyncSettings />
</SettingGroup>
