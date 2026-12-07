<script lang="ts">
  import ChoiceControl from "$lib/ui/ChoiceControl.svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import FolderList from "$lib/components/FolderList.svelte";
  import { api, type SetupState } from "$lib/api/api";
  import { artworkChanged } from "$lib/state/artwork.svelte";
  import { prefs, setPref } from "$lib/state/prefs.svelte";
  import { formatBytes } from "$lib/utils/format";
  import { libraryGroups } from "$lib/utils/libraryGroups";
  import SourceOrder from "../SourceOrder.svelte";
  import StorageUsage from "../StorageUsage.svelte";

  let { setup }: { setup: SetupState } = $props();

  let clearingArtwork = $state(false);
  let artworkCacheNote = $state("");
  async function clearArtworkCache() {
    clearingArtwork = true;
    artworkCacheNote = "";
    try {
      const freed = await api.clearArtworkCache();
      artworkCacheNote = `Cleared ${formatBytes(freed)}. Covers download again as games come into view.`;
      await artworkChanged();
    } catch (error) {
      artworkCacheNote = `Couldn't clear the artwork cache: ${error}`;
    } finally {
      clearingArtwork = false;
    }
  }
</script>

<SettingGroup>
  <SettingRow>
    {#snippet caption()}<span title={libraryGroups.find((g) => g.id === prefs.libraryGroup)?.hint}>Group games by</span>{/snippet}
    <ChoiceControl label="Group games by" options={libraryGroups} value={prefs.libraryGroup} onchange={(value) => setPref("libraryGroup", value)} />
  </SettingRow>
</SettingGroup>
<SettingGroup heading="Storage">
  <StorageUsage />
  <FolderList
    canPick={setup.can_pick_folder}
    places={setup.source === "romm" ? ["roms", "saves", "bios", "recomps", "emulators"] : ["saves", "bios", "recomps", "emulators"]}
  />
  <div class="row cache-row">
    <span>Cover cache<span class="muted sub">Covers you picked yourself stay</span></span>
    <button class="btn compact-btn" aria-label="Clear cover cache" onclick={clearArtworkCache} disabled={clearingArtwork}>Clear</button>
  </div>
  {#if artworkCacheNote}<p class="muted small" role="status">{artworkCacheNote}</p>{/if}
</SettingGroup>
<SettingGroup heading="Where things come from">
  <SourceOrder kind="roms" label="Games" />
  <SourceOrder kind="bios" label="BIOS" />
</SettingGroup>

<style>
  .cache-row {
    align-items: center;
  }
</style>
