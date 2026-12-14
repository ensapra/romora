<script lang="ts">
  import ChoiceControl from "$lib/ui/ChoiceControl.svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import FolderList from "$lib/components/FolderList.svelte";
  import { api, type SetupState } from "$lib/api/api";
  import { artworkChanged } from "$lib/state/artwork.svelte";
  import { prefs, setPref } from "$lib/state/prefs.svelte";
  import { formatBytes } from "$lib/utils/format";
  import { lib } from "$lib/state/state.svelte";
  import { makeShortcuts, shortcutsAvailable } from "$lib/state/shortcuts.svelte";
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
      artworkCacheNote = `Cleared ${formatBytes(freed)}. Pictures download again as they come into view.`;
      await artworkChanged();
    } catch (error) {
      artworkCacheNote = `Couldn't clear the artwork cache: ${error}`;
    } finally {
      clearingArtwork = false;
    }
  }

  // Off keeps every game file and save on this device; removing a game then only removes its
  // port or emulator. Starts on with RomM (its copies stay there), off with only local folders.
  async function toggleDeleteLocal() {
    const want = !lib.allowDeleteLocal;
    lib.allowDeleteLocal = want;
    lib.allowDeleteLocal = await api.setAllowDeleteLocal(want).catch(() => !want);
  }

  let makingShortcuts = $state(false);
  let shortcutsNote = $state("");
  async function createShortcuts() {
    makingShortcuts = true;
    shortcutsNote = await makeShortcuts(lib.games.filter((g) => g.downloaded));
    makingShortcuts = false;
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
  <Toggle checked={lib.allowDeleteLocal} onclick={toggleDeleteLocal}>
    <span>Allow deleting local files<span class="muted sub">Off: removing a game only removes its port or emulator; game files and saves always stay</span></span>
  </Toggle>
  <FolderList
    canPick={setup.can_pick_folder}
    places={[...(setup.source === "romm" ? (["roms"] as const) : []), "saves", "bios", "recomps", "emulators", ...(shortcutsAvailable() ? (["shortcuts"] as const) : [])]}
  />
  <div class="row cache-row">
    <span>Artwork cache<span class="muted sub">Covers, icons and pictures kept on this device. Covers you picked yourself stay</span></span>
    <button class="btn compact-btn" aria-label="Clear artwork cache" onclick={clearArtworkCache} disabled={clearingArtwork}>Clear</button>
  </div>
  {#if artworkCacheNote}<p class="muted small" role="status">{artworkCacheNote}</p>{/if}
  {#if shortcutsAvailable()}
    <!-- Other front ends (iiSU, ES-DE, Playnite...) start games through Romora, so saves still sync. -->
    <div class="row cache-row">
      <span>Game shortcuts<span class="muted sub">For other front ends: one per game on this device, by console, in the Shortcuts folder</span></span>
      <button class="btn compact-btn" aria-label="Make game shortcuts" onclick={createShortcuts} disabled={makingShortcuts}>Make</button>
    </div>
    {#if shortcutsNote}<p class="muted small" role="status">{shortcutsNote}</p>{/if}
  {/if}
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
