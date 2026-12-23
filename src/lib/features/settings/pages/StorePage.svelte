<script lang="ts">
  import { onMount } from "svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import { api } from "$lib/api/api";
  import { checkAppUpdates } from "$lib/state/appUpdates.svelte";
  import { prefs, setPref, storeSectionInfo } from "$lib/state/prefs.svelte";
  import SourceOrder from "../SourceOrder.svelte";

  /** Store sections: show or hide one, or move it up or down. */
  function toggleStoreSection(index: number) {
    setPref("storeSections", prefs.storeSections.map((s, i) => (i === index ? { ...s, on: !s.on } : s)));
  }
  function moveStoreSection(index: number, direction: -1 | 1) {
    const list = [...prefs.storeSections];
    const to = index + direction;
    if (to < 0 || to >= list.length) return;
    [list[index], list[to]] = [list[to], list[index]];
    setPref("storeSections", list);
  }

  let prereleases = $state(false);
  async function togglePrereleases() {
    prereleases = !prereleases;
    try {
      await api.setPrereleases(prereleases);
      void checkAppUpdates();
    } catch {
      prereleases = !prereleases;
    }
  }
  /** Android 8 and newer: whether apps are installed with Romora's save bridge. */
  let patching = $state({ available: false, on: true });
  let patchError = $state("");
  async function togglePatching() {
    patching.on = !patching.on;
    patchError = "";
    try {
      await api.setAppPatching(patching.on);
    } catch (e) {
      patching.on = !patching.on;
      patchError = String(e);
    }
  }
  onMount(() => {
    api.prereleases().then((on) => (prereleases = on)).catch(() => {});
    api.appPatching().then((p) => (patching = p)).catch(() => {});
  });
</script>

<SettingGroup heading="Where ports and emulators come from">
  <SourceOrder kind="ports" label="Ports" />
  <SourceOrder kind="emulators" label="Emulators" />
</SettingGroup>
<SettingGroup heading="Store sections">
  {#each prefs.storeSections as section, index (section.id)}
    <div class="store-section">
      <Toggle checked={section.on} onclick={() => toggleStoreSection(index)}>
        <span>{storeSectionInfo[section.id].label}<span class="muted sub">{storeSectionInfo[section.id].hint}</span></span>
      </Toggle>
      <div class="reorder">
        <button class="btn ghost" onclick={() => moveStoreSection(index, -1)} disabled={index === 0} aria-label="Move {storeSectionInfo[section.id].label} up" title="Move up">↑</button>
        <button class="btn ghost" onclick={() => moveStoreSection(index, 1)} disabled={index === prefs.storeSections.length - 1} aria-label="Move {storeSectionInfo[section.id].label} down" title="Move down">↓</button>
      </div>
    </div>
  {/each}
</SettingGroup>
<SettingGroup heading="What the Store shows">
  <Toggle checked={prefs.hideAi} onclick={() => setPref("hideAi", !prefs.hideAi)}>
    <span>Hide AI-generated ports and emulators<span class="muted sub">Ones their source says were made mostly with AI. Ones you installed stay</span></span>
  </Toggle>
</SettingGroup>
<SettingGroup heading="Updates">
  <Toggle checked={prereleases} onclick={togglePrereleases}>
    <span>Offer pre-releases as updates<span class="muted sub">For ports and emulators on stable releases. One you installed as a pre-release or nightly keeps to that channel either way</span></span>
  </Toggle>
</SettingGroup>

{#if patching.available}
  <SettingGroup heading="Android apps">
    <Toggle checked={patching.on} onclick={togglePatching}>
      <span>Sync saves of Android apps<span class="muted sub">Romora adds a save bridge to the ports and emulators it installs, so it can reach their saves. Off: new installs come as they are, and saves an app keeps to itself stay on this device</span></span>
    </Toggle>
    {#if patchError}<p class="error small" role="alert">{patchError}</p>{/if}
  </SettingGroup>
{/if}

<style>
  .reorder { display: flex; gap: 4px; margin-left: auto; }
  /* The toggle and its arrows share one card. */
  .store-section { display: flex; align-items: center; gap: 4px; background: var(--surface); border-radius: var(--radius-control); padding-right: 6px; }
  .store-section :global(.toggle) { flex: 1; min-width: 0; background: transparent; }
  .reorder .btn { min-width: 36px; padding: 5px; }
</style>
