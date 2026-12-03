<script lang="ts">
  import { api, type SetupState } from "./api";

  let { setup, onClose, onChangeSource }: { setup: SetupState; onClose: () => void; onChangeSource: () => void } =
    $props();

  let confirming = $state(false);

  async function changeSource() {
    await api.resetSetup();
    onChangeSource();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onClose()} />

<div class="scrim" onclick={onClose} role="presentation"></div>
<aside class="sheet" aria-label="Settings">
  <header>
    <h2>Settings</h2>
    <button class="btn ghost" onclick={onClose}>Done</button>
  </header>

  <section>
    <h3>Library</h3>
    {#if setup.source === "romm"}
      <div class="row">
        <span>RomM server</span>
        <span class="muted">{setup.romm_url}</span>
      </div>
      <div class="row">
        <span>Signed in as</span>
        <span class="muted">{setup.username}</span>
      </div>
      <div class="row">
        <span>Downloads</span>
        <span class="muted path">{setup.download_dir}</span>
      </div>
    {:else if setup.source === "local"}
      <div class="row">
        <span>Games folder</span>
        <span class="muted path">{setup.local_path}</span>
      </div>
    {/if}

    {#if confirming}
      <p class="muted small">
        {setup.source === "romm" ? "You'll be signed out. Downloaded games stay on this device." : "Your games folder is left as it is."}
      </p>
      <div class="actions">
        <button class="btn ghost" onclick={() => (confirming = false)}>Cancel</button>
        <button class="btn primary" onclick={changeSource}>Change library</button>
      </div>
    {:else}
      <button class="btn" onclick={() => (confirming = true)}>
        {setup.source === "romm" ? "Sign out or switch library" : "Switch library"}
      </button>
    {/if}
  </section>
</aside>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.5);
    animation: fade 0.15s;
  }
  .sheet {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(420px, 100%);
    background: var(--bg);
    border-left: 1px solid var(--line);
    padding: 22px 24px;
    display: flex;
    flex-direction: column;
    gap: 24px;
    animation: slide 0.2s ease-out;
    overflow-y: auto;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  h2 {
    margin: 0;
    font-size: 1.3rem;
  }
  h3 {
    margin: 0 0 6px;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 14px;
    background: var(--surface);
    border-radius: 10px;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }
  .small {
    font-size: 0.88rem;
    margin: 4px 0 0;
  }
  .actions {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
  }
  @keyframes slide {
    from {
      transform: translateX(30px);
      opacity: 0;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
