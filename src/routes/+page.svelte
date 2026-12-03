<script lang="ts">
  import { onMount } from "svelte";
  import type { Update } from "@tauri-apps/plugin-updater";
  import { api, inApp, type SetupState } from "$lib/api";
  import { findUpdate, installAndRestart } from "$lib/updater";
  import Welcome from "$lib/Welcome.svelte";
  import Shell from "$lib/Shell.svelte";
  import Settings from "$lib/Settings.svelte";
  import { startInput } from "$lib/gamepad.svelte";
  import { applyTheme } from "$lib/prefs.svelte";

  let setup = $state<SetupState | null>(null);
  let settingsOpen = $state(false);
  let update = $state<Update | null>(null);
  let updating = $state(false);

  async function refreshSetup() {
    setup = await api.setupState();
  }

  onMount(async () => {
    applyTheme();
    startInput();
    await refreshSetup();
    if (inApp) update = await findUpdate();
  });

  async function applyUpdate() {
    if (!update) return;
    updating = true;
    await installAndRestart(update).catch(() => (updating = false));
  }
</script>

{#if !inApp}
  <div class="preview">Preview with sample data. Nothing here connects to a real server.</div>
{/if}

{#if update}
  <div class="update">
    <span>Romora {update.version} is ready</span>
    <button class="btn primary" onclick={applyUpdate} disabled={updating}>
      {updating ? "Updating..." : "Update and restart"}
    </button>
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
      onChangeSource={() => ((settingsOpen = false), refreshSetup())}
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
