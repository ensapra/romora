<script lang="ts">
  import { onMount } from "svelte";
  import { api, inApp, type SetupState } from "$lib/api";
  import { download, restart, startUpdateChecks, updates } from "$lib/updater.svelte";
  import { platform } from "$lib/platform.svelte";
  import Welcome from "$lib/Welcome.svelte";
  import TitleBar from "$lib/TitleBar.svelte";
  import Shell from "$lib/Shell.svelte";
  import Settings from "$lib/Settings.svelte";
  import { startInput } from "$lib/gamepad.svelte";
  import { applyTheme } from "$lib/prefs.svelte";
  import { loadGames } from "$lib/state.svelte";

  let setup = $state<SetupState | null>(null);
  let settingsOpen = $state(false);
  let dismissed = $state("");

  async function refreshSetup() {
    setup = await api.setupState();
  }

  async function onSourcesChanged(sourceCount: number) {
    await refreshSetup();
    await loadGames(true);
    if (sourceCount === 0) settingsOpen = false;
  }

  onMount(() => {
    applyTheme();
    const stopInput = startInput();
    void refreshSetup().catch(() => {});
    const stopUpdateChecks = startUpdateChecks();
    return () => {
      stopInput();
      stopUpdateChecks();
    };
  });
</script>

<!-- Colour channels for the install fill on game covers. -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true">
  <filter id="romora-only-r" color-interpolation-filters="sRGB"><feColorMatrix type="matrix" values="1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0" /></filter>
  <filter id="romora-only-g" color-interpolation-filters="sRGB"><feColorMatrix type="matrix" values="0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0" /></filter>
  <filter id="romora-only-b" color-interpolation-filters="sRGB"><feColorMatrix type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0" /></filter>
</svg>
<TitleBar />

{#if !inApp}
  <div class="preview">Preview with sample data. Nothing here connects to a real server.</div>
{/if}

{#if updates.available && dismissed !== updates.available}
  <div class="update">
    {#if updates.status === "ready"}
      <span>Romora {updates.available} is ready. Restart to finish updating.</span>
      <button class="btn ghost" onclick={() => (dismissed = updates.available ?? "")}>Later</button>
      <button class="btn primary" onclick={restart}>Restart now</button>
    {:else if updates.status === "downloading"}
      <span>Downloading Romora {updates.available}… {Math.round(updates.progress * 100)}%</span>
    {:else}
      <span>Romora {updates.available} is available</span>
      <button class="btn ghost" onclick={() => (dismissed = updates.available ?? "")}>Later</button>
      <button class="btn primary" onclick={download}>{platform.info.capabilities.app_updates === "external" ? "Download" : "Update"}</button>
    {/if}
  </div>
{/if}

{#if setup && !setup.source}
  <Welcome canPickFolder={setup.can_pick_folder} onDone={refreshSetup} />
{:else if setup}
  <Shell {setup} onOpenSettings={() => (settingsOpen = true)} />
  {#if settingsOpen}
    <Settings
      {setup}
      onClose={() => (settingsOpen = false)}
      onSourcesChanged={onSourcesChanged}
    />
  {/if}
{/if}

<style>
  .preview {
    text-align: center;
    font-size: 0.8rem;
    color: var(--muted);
    padding: 6px;
    background: var(--surface);
  }
  .update {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 14px;
    padding: 8px 16px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
    font-size: 0.9rem;
  }
  .update .btn {
    padding: 6px 12px;
  }
</style>
