<script lang="ts">
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import { api, inApp, type SetupState } from "$lib/api/api";
  import { download, restart, startUpdateChecks, updates } from "$lib/state/updater.svelte";
  import { platform } from "$lib/platform/platform.svelte";
  import Welcome from "$lib/features/welcome/Welcome.svelte";
  import TitleBar from "$lib/features/shell/TitleBar.svelte";
  import Shell from "$lib/features/shell/Shell.svelte";
  import Settings from "$lib/features/settings/Settings.svelte";
  import { startInput, typing } from "$lib/state/gamepad.svelte";
  import TextEntry from "$lib/ui/TextEntry.svelte";
  import { applyTheme } from "$lib/state/prefs.svelte";
  import { lib, loadGames } from "$lib/state/state.svelte";
  import { followSystemInsets } from "$lib/utils/insets";

  let setup = $state<SetupState | null>(null);
  let settingsOpen = $state(false);
  let dismissed = $state("");
  let showNotice = $state(false);
  let showPlaying = $state(false);
  let showUpdate = $state(false);

  // Each pop-up shows for a few seconds; its timer line runs out and hides it (hover pauses it).
  const noticePhase = $derived(lib.notice);
  const playingPhase = $derived(lib.playing ? `${lib.playing.id}:${lib.playing.stage}` : "");
  const updatePhase = $derived(updates.available && dismissed !== updates.available ? `${updates.available}:${updates.status}` : "");
  $effect(() => { showNotice = !!noticePhase; });
  $effect(() => { showPlaying = !!playingPhase; });
  $effect(() => { showUpdate = !!updatePhase; });
  const noticeIsError = $derived(/error|failed|could not|can't|cannot|not synced/i.test(lib.notice));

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
    const stopInsets = followSystemInsets();
    const stopInput = startInput();
    void refreshSetup().catch(() => {});
    const stopUpdateChecks = startUpdateChecks();
    return () => {
      stopInsets();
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
  <!-- A game here without its way to play: its game (red) and save (blue), no green yet. -->
  <filter id="romora-no-g" color-interpolation-filters="sRGB"><feColorMatrix type="matrix" values="1 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0" /></filter>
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

{#if typing.field}
  {#key typing.field}<TextEntry field={typing.field} />{/key}
{/if}

{#snippet timer(onDone: () => void, hold = false, phase = "")}
  <!-- Restarts whenever what the pop-up says changes. -->
  {#key phase}<span class="timer" class:hold aria-hidden="true" onanimationend={onDone}></span>{/key}
{/snippet}

<div class="notification-stack" role="region" aria-label="Notifications">
  {#if showUpdate && updates.available && dismissed !== updates.available}
      <div class="toast update" in:fly={{ x: 40, duration: 260 }} out:fly={{ x: 40, duration: 220 }}>
        <span class="badge" aria-hidden="true">
          <svg viewBox="0 0 24 24"><path d="M12 4v11m0 0-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
        </span>
        <div class="body">
          {#if updates.status === "ready"}
            <strong>Update ready</strong>
            {#if platform.info.capabilities.app_updates === "apk"}
              <span class="text">Romora {updates.available} is downloaded. Install it to finish.</span>
            {:else}
              <span class="text">Romora {updates.available} is installed. Restart to finish.</span>
            {/if}
            <div class="actions">
              <button class="btn primary" onclick={restart}>{platform.info.capabilities.app_updates === "apk" ? "Install" : "Restart now"}</button>
              <button class="btn ghost" onclick={() => (dismissed = updates.available ?? "")}>Later</button>
            </div>
          {:else if updates.status === "downloading"}
            <strong>Updating Romora</strong>
            <span class="text">Downloading {updates.available}… {Math.round(updates.progress * 100)}%</span>
            <span class="bar"><span style:width="{Math.round(updates.progress * 100)}%"></span></span>
          {:else}
            <strong>Update available</strong>
            <span class="text">Romora {updates.available} is out.</span>
            <div class="actions">
              <button class="btn primary" onclick={() => download()}>Update</button>
              <button class="btn ghost" onclick={() => (dismissed = updates.available ?? "")}>Later</button>
            </div>
          {/if}
        </div>
        <button class="close" aria-label="Close" onclick={() => (showUpdate = false)}><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6 6 18" /></svg></button>
        {@render timer(() => (showUpdate = false), updates.status === "downloading", updatePhase)}
      </div>
  {/if}

  {#if showPlaying && lib.playing}
    {@const g = lib.games.find((game) => game.id === lib.playing?.id)}
      <div class="toast playing" role="status" aria-live="polite" in:fly={{ x: 40, duration: 260 }} out:fly={{ x: 40, duration: 220 }}>
        <span class="badge" aria-hidden="true">
          {#if lib.playing.stage !== "preparing" && lib.playing.stage !== "syncing"}
            <svg viewBox="0 0 24 24"><path class="fillpath" d="M8 5.5v13l10.5-6.5z" /></svg>
          {:else}
            <span class="spin"></span>
          {/if}
        </span>
        <div class="body">
          <strong>{g?.name ?? "Game"}</strong>
          <span class="text">
            {#if lib.playing.stage === "preparing"}Getting ready{lib.playing.with ? ` with ${lib.playing.with}` : ""}…
            {:else if lib.playing.stage === "syncing"}Syncing saves…
            {:else}Playing{lib.playing.with ? ` with ${lib.playing.with}` : ""}. Saves sync when it closes.{/if}
          </span>
        </div>
        <button class="close" aria-label="Close" onclick={() => (showPlaying = false)}><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6 6 18" /></svg></button>
        {@render timer(() => (showPlaying = false), lib.playing.stage === "preparing" || lib.playing.stage === "syncing", playingPhase)}
      </div>
  {/if}

  {#if showNotice && lib.notice}
      <div class="toast notice" class:error={noticeIsError} role="status" aria-live="polite" in:fly={{ x: 40, duration: 260 }} out:fly={{ x: 40, duration: 220 }}>
        <span class="badge" aria-hidden="true">
          {#if noticeIsError}
            <svg viewBox="0 0 24 24"><path d="M12 7.5v6M12 16.8v.2" /><circle cx="12" cy="12" r="9" /></svg>
          {:else}
            <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" /><path d="M12 11v5.5M12 7.6v.2" /></svg>
          {/if}
        </span>
        <div class="body">
          <span class="text">{lib.notice}</span>
          {#if lib.noticeAction?.for === lib.notice}
            <div class="actions">
              <button class="btn primary" onclick={() => lib.noticeAction?.run()}>{lib.noticeAction?.label}</button>
            </div>
          {/if}
        </div>
        <button class="close" aria-label="Dismiss" onclick={() => ((lib.notice = ""), (lib.noticeAction = null))}><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6 6 18" /></svg></button>
        {@render timer(() => (showNotice = false), noticeIsError, noticePhase)}
      </div>
  {/if}
</div>

<style>
  .preview {
    text-align: center;
    font-size: var(--font-caption);
    color: var(--muted);
    padding: 6px;
    background: var(--surface);
  }
  .notification-stack {
    position: fixed;
    right: calc(16px + var(--safe-right));
    bottom: calc(16px + var(--safe-bottom));
    z-index: 1000;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 10px;
    width: min(380px, calc(100vw - 32px));
    /* Never scrolls: the slide-in would otherwise flash a scrollbar. At most three show. */
    overflow: visible;
    pointer-events: none;
  }
  .notification-stack > :global(*) { pointer-events: auto; }
  .notification-stack > :global(:nth-last-child(n + 4)) { display: none; }
  .toast {
    --tone: var(--accent);
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 14px 12px 16px 14px;
    overflow: hidden;
    background: color-mix(in srgb, var(--surface) 82%, transparent);
    backdrop-filter: blur(18px) saturate(1.3);
    border: 1px solid color-mix(in srgb, var(--text) 9%, transparent);
    border-radius: var(--radius-dialog);
    box-shadow: 0 18px 48px color-mix(in srgb, var(--media-black) 38%, transparent), inset 0 1px 0 color-mix(in srgb, var(--text) 6%, transparent);
    font-size: var(--font-small);
    line-height: 1.4;
  }
  .toast.error { --tone: var(--danger); }
  .badge {
    flex: none;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: var(--radius-control);
    color: var(--tone);
    background: color-mix(in srgb, var(--tone) 16%, transparent);
  }
  .badge svg { width: 19px; height: 19px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .badge .fillpath { fill: currentColor; stroke: none; }
  .spin { width: 16px; height: 16px; border-radius: 50%; border: 2px solid color-mix(in srgb, var(--tone) 30%, transparent); border-top-color: var(--tone); animation: spin 0.8s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .body { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; padding-top: 1px; }
  .body strong { font-weight: 600; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .text { color: color-mix(in srgb, var(--text) 72%, transparent); overflow-wrap: anywhere; }
  .body strong + .text { font-size: var(--font-caption); }
  .actions { display: flex; gap: 8px; margin-top: 10px; }
  .actions .btn { padding: 6px 14px; font-size: var(--font-caption); }
  .bar { display: block; height: 4px; margin-top: 8px; border-radius: var(--radius-xs); background: color-mix(in srgb, var(--text) 10%, transparent); overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--tone); border-radius: inherit; transition: width 0.3s; }
  .close {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    margin: -4px -2px 0 0;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .close:hover, .close:focus-visible { background: color-mix(in srgb, var(--text) 8%, transparent); color: var(--text); }
  .close svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; }
  /* The time left before it goes: a thin line along the bottom; hovering holds it. */
  .timer {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 2px;
    width: 100%;
    background: var(--tone);
    opacity: 0.7;
    transform-origin: left;
    animation: drain 6s linear forwards;
  }
  .timer.hold { display: none; }
  .toast:hover .timer, .toast:focus-within .timer { animation-play-state: paused; }
  @keyframes drain { from { transform: scaleX(1); } to { transform: scaleX(0); } }
  /* Phones: across the width, above the bottom tab bar. */
  @media (max-width: 600px) {
    .notification-stack { left: 10px; right: 10px; width: auto; bottom: calc(76px + var(--safe-bottom)); }
  }
  @media (prefers-reduced-motion: reduce) { .spin { animation: none; } }
</style>
