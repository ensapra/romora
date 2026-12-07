<script lang="ts">
  import ChoiceControl from "$lib/ui/ChoiceControl.svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import { github } from "$lib/state/github.svelte";
  import { setSyncEnabled, sync } from "$lib/state/settingsSync.svelte";
  import GithubAccount from "../GithubAccount.svelte";
  import SyncSettings from "../SyncSettings.svelte";

  const syncOptions = [{ id: "all", label: "Everything" }, { id: "none", label: "Nothing" }];
</script>

<SettingGroup heading="GitHub">
  <GithubAccount />
  {#if github.login}
    <SettingRow>
      {#snippet caption()}<span>What to sync</span>{/snippet}
      <ChoiceControl label="What to sync" options={syncOptions} value={sync.enabled ? "all" : "none"} onchange={(value) => setSyncEnabled(value === "all")} />
    </SettingRow>
  {/if}
  <SyncSettings />
</SettingGroup>
