<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import { api, inApp, type SetupState } from "$lib/api";
  import { download, restart, startUpdateChecks, updates } from "$lib/updater.svelte";
  import { platform } from "$lib/platform.svelte";
  import Welcome from "$lib/Welcome.svelte";
  import TitleBar from "$lib/TitleBar.svelte";
  import Shell from "$lib/Shell.svelte";
  import Settings from "$lib/Settings.svelte";
  import { startInput } from "$lib/gamepad.svelte";
  import { applyTheme } from "$lib/prefs.svelte";
  import { lib, loadGames } from "$lib/state.svelte";

  let setup = $state<SetupState | null>(null);
  let settingsOpen = $state(false);
  let dismissed = $state("");
  let showNotice = $state(false);
  let showPlaying = $state(false);
  let showUpdate = $state(false);

  $effect(() => {
    const message = lib.notice;
    showNotice = !!message;
    if (!message) return;
    const timer = setTimeout(() => (showNotice = false), 5_000);
    return () => clearTimeout(timer);
  });
  $effect(() => {
    const phase = lib.playing ? `${lib.playing.id}:${lib.playing.stage}` : "";
    showPlaying = !!phase;
    if (!phase) return;
    const timer = setTimeout(() => (showPlaying = false), 5_000);
    return () => clearTimeout(timer);
  });
  $effect(() => {
    const phase = updates.available && dismissed !== updates.available ? `${updates.available}:${updates.status}` : "";
    showUpdate = !!phase;
    if (!phase) return;
    const timer = setTimeout(() => (showUpdate = false), 5_000);
    return () => clearTimeout(timer);
  });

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
  <!-- A playable game whose saves are out of sync loses its blue (save) channel. -->
  <filter id="romora-no-b" color-interpolation-filters="sRGB"><feColorMatrix type="matrix" values="1 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0" /></filter>
  <filter id="romora-only-b" color-interpolation-filters="sRGB"><feColorMatrix type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0" /></filter>
</svg>
<TitleBar />

{#if !inApp}
  <div class="preview">Preview with sample data. Nothing here connects to a real server.</div>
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

<div class="notification-stack" role="region" aria-label="Notifications">
{#if showUpdate && updates.available && dismissed !== updates.available}
  <div class="update" out:fade={{ duration: 320 }}>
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

    {#if showPlaying && lib.playing}
      {@const g = lib.games.find((game) => game.id === lib.playing?.id)}
      <div class="playing" role="status" aria-live="polite" out:fade={{ duration: 320 }}>
        <span class="pulse" aria-hidden="true"></span>
        <span>
          {#if lib.playing.stage === "preparing"}Getting {g?.name ?? "the game"} ready{lib.playing.with ? ` with ${lib.playing.with}` : ""}…
          {:else if lib.playing.stage === "syncing"}Syncing saves for {g?.name ?? "the game"}…
          {:else}Playing {g?.name ?? "a game"}{lib.playing.with ? ` with ${lib.playing.with}` : ""}. Saves sync when it closes.{/if}
        </span>
      </div>
    {/if}

    {#if showNotice && lib.notice}
      <div class="notice" class:error={/error|failed/i.test(lib.notice)} role="status" aria-live="polite" out:fade={{ duration: 320 }}>
        <span>{lib.notice}</span>
        {#if lib.noticeAction?.for === lib.notice}
          <button class="btn ghost" onclick={() => lib.noticeAction?.run()}>{lib.noticeAction?.label}</button>
        {/if}
        <button class="btn ghost" onclick={() => ((lib.notice = ""), (lib.noticeAction = null))}>Dismiss</button>
      </div>
    {/if}
  </div>

<style>
  .preview {
    text-align: center;
    font-size: 0.8rem;
    color: var(--muted);
    padding: 6px;
    background: var(--surface);
  }
  .notification-stack {
    position: fixed;
    right: 0;
    bottom: 0;
    z-index: 1000;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
    width: min(440px, 100vw);
    max-height: calc(100dvh - var(--titlebar, 0px));
    overflow-y: auto;
    padding: 0 env(safe-area-inset-right) env(safe-area-inset-bottom) 0;
    pointer-events: none;
  }
  .notification-stack > :global(*) { pointer-events: auto; }
  .notice,
  .playing,
  .update {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 12px 16px;
    background: color-mix(in srgb, var(--surface) 94%, transparent);
    backdrop-filter: blur(12px);
    border: 1px solid var(--line);
    border-left: 4px solid var(--accent);
    border-right: 0;
    border-radius: 12px 0 0 12px;
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.28);
    font-size: 0.9rem;
    line-height: 1.35;
  }
  .notice.error { border-left-color: var(--danger); }
  .pulse { flex: none; width: 8px; height: 8px; border-radius: 50%; background: var(--accent); animation: beat 1.2s ease-in-out infinite; }
  @keyframes beat { 50% { transform: scale(0.5); } }
  .notice span,
  .playing span,
  .update span { min-width: 0; overflow-wrap: anywhere; }
  .notice .btn,
  .update .btn {
    padding: 6px 12px;
  }
</style>
