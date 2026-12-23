<script lang="ts">
  import { onMount } from "svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import { api, inApp, type DownloadSettings } from "$lib/api/api";
  import { isAndroid, platform } from "$lib/platform/platform.svelte";
  import { prefs, setPref } from "$lib/state/prefs.svelte";
  import { checkNow, download, restart, updates } from "$lib/state/updater.svelte";

  // Kept by Romora's core (the queue follows them).
  let dl = $state<DownloadSettings>({ max_downloads: 2, max_speed_mbps: 0, auto_update_apps: true });
  async function setDl(change: Partial<DownloadSettings>) {
    const before = dl;
    dl = { ...dl, ...change };
    try {
      dl = await api.setDownloadSettings(dl);
    } catch {
      dl = before;
    }
  }
  onMount(() => {
    api.downloadSettings().then((s) => (dl = s)).catch(() => {});
  });
</script>

<SettingGroup heading="Romora">
<div class="row">
  <span class="muted small">
    {#if updates.status === "checking"}Checking…
    {:else if updates.status === "downloading"}Downloading {updates.available}… {Math.round(updates.progress * 100)}%
    {:else if updates.status === "ready"}{updates.available} is ready. {platform.info.capabilities.app_updates === "apk" ? "Install" : "Restart"} to finish.
    {:else if updates.status === "error"}{updates.available ? "Couldn't update" : "Couldn't check"}: {updates.error}
    {:else if updates.available}{updates.available} is available
    {:else if updates.lastChecked}Up to date
    {:else}Not checked yet{/if}
  </span>
  {#if updates.status === "ready"}
    <button class="btn primary compact-btn" onclick={restart}>{platform.info.capabilities.app_updates === "apk" ? "Install" : "Restart now"}</button>
  {:else if updates.available && updates.status !== "downloading"}
    <button class="btn primary compact-btn" onclick={() => download()}>Update</button>
  {:else}
    <button class="btn compact-btn" onclick={checkNow} disabled={!inApp || updates.status === "checking"}>Check for updates</button>
  {/if}
</div>
<Toggle checked={prefs.autoCheck} onclick={() => setPref("autoCheck", !prefs.autoCheck)}>
  <span>Check for updates automatically</span>
</Toggle>
  {#if platform.info.capabilities.app_updates !== "unavailable"}
  <Toggle checked={prefs.autoInstall} onclick={() => setPref("autoInstall", !prefs.autoInstall)}>
    <span>Download updates automatically<span class="muted sub">{platform.info.capabilities.app_updates === "apk" ? "Then tap Install; Android asks you to confirm" : "Installed the next time you restart Romora"}</span></span>
  </Toggle>
  <Toggle checked={prefs.includeBeta} onclick={() => { setPref("includeBeta", !prefs.includeBeta); void checkNow(); }}>
    <span>Include betas<span class="muted sub">Get beta pre-releases early; they may have bugs</span></span>
  </Toggle>
  {:else}
    <p class="muted small">App updates are unavailable on this device.</p>
{/if}

</SettingGroup>
<SettingGroup heading="Ports and emulators">
  <Toggle checked={dl.auto_update_apps} onclick={() => setDl({ auto_update_apps: !dl.auto_update_apps })}>
    <span>Update automatically<span class="muted sub">{isAndroid() ? "Before a game starts. Android asks you to confirm; close its screen to keep your version" : "In the background and before a game starts. A game that's open keeps its version until it closes"}</span></span>
  </Toggle>
</SettingGroup>
<SettingGroup heading="Downloads">
  <SettingRow controlId="settings-downloads-at-the-same-time">
    {#snippet caption()}<span>At the same time</span>{/snippet}
    <input id="settings-downloads-at-the-same-time" class="field num" type="number" min="1" max="8" step="1" value={dl.max_downloads} aria-label="Downloads at the same time"
      onchange={(e) => setDl({ max_downloads: Math.min(8, Math.max(1, Math.round(Number(e.currentTarget.value) || 1))) })} />
  </SettingRow>
  <SettingRow controlId="settings-max-download-speed-in-mb-s">
    {#snippet caption()}<span>Max speed <span class="muted">MB/s</span></span>{/snippet}
    <input id="settings-max-download-speed-in-mb-s" class="field num" type="number" min="0" step="1" value={dl.max_speed_mbps || ""} placeholder="No limit" aria-label="Max download speed in MB/s"
      onchange={(e) => setDl({ max_speed_mbps: Math.max(0, Math.round(Number(e.currentTarget.value) || 0)) })} />
  </SettingRow>
</SettingGroup>
