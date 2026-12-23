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
  // App container (Android only, on by default): the switch shows where the build has it.
  let container = $state({ available: false, on: true });
  let patching = $state({ available: false, on: false });
  let patchError = $state("");
  let patchBusy = $state(false);
  async function togglePatching() {
    if (patchBusy) return;
    patchBusy = true;
    patchError = "";
    try {
      await api.setAppPatching(!patching.on);
      patching.on = !patching.on;
      if (patching.on) container.on = false;
    } catch (e) { patchError = String(e); }
    finally { patchBusy = false; }
  }
  async function toggleContainer() {
    container.on = !container.on;
    try {
      await api.setAppContainer(container.on);
      if (container.on) patching.on = false;
    } catch {
      container.on = !container.on;
    }
  }
  onMount(() => {
    api.prereleases().then((on) => (prereleases = on)).catch(() => {});
    api.appContainer().then((c) => (container = c)).catch(() => {});
    api.appPatching().then((c) => (patching = c)).catch(() => {});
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

{#if container.available}
  <SettingGroup heading="Android apps">
    <Toggle checked={container.on} onclick={toggleContainer}>
      <span>Install Android apps inside Romora<span class="muted sub">Emulators and ports run in Romora's own app container, so their saves sync. Apps installed outside it before need installing again. Romora restarts to apply it</span></span>
    </Toggle>
    {#if patching.available}
      <Toggle checked={patching.on} onclick={togglePatching} disabled={patchBusy}>
        <span>Patch Android apps for save sync (experimental)<span class="muted sub">Android 8 or later. Installs apps normally with a save bridge and turns off the container. Romora restarts when enabled. Back up saves before removing an official install. Keep Romora installed: reinstalling it loses the key needed to update patched apps</span></span>
      </Toggle>
      {#if patchError}<p class="muted" role="alert">{patchError}</p>{/if}
    {/if}
  </SettingGroup>
{/if}

<style>
  .reorder { display: flex; gap: 4px; margin-left: auto; }
  /* The toggle and its arrows share one card. */
  .store-section { display: flex; align-items: center; gap: 4px; background: var(--surface); border-radius: var(--radius-control); padding-right: 6px; }
  .store-section :global(.toggle) { flex: 1; min-width: 0; background: transparent; }
  .reorder .btn { min-width: 36px; padding: 5px; }
</style>
