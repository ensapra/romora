<script lang="ts">
  import { github } from "./github.svelte";
  import { pull, setPassphrase, setSyncEnabled, sync } from "./settingsSync.svelte";

  let editing = $state(false);
  let passphrase = $state("");

  async function save() {
    await setPassphrase(passphrase);
    passphrase = "";
    editing = false;
  }
</script>

{#if github.login}
  <button class="toggle" role="switch" aria-checked={sync.enabled} onclick={() => setSyncEnabled(!sync.enabled)}>
    <span>Sync settings with GitHub</span><span class="knob" class:on={sync.enabled}></span>
  </button>
  {#if sync.enabled}
    <p class="muted small">
      Theme, grid and button icons are kept in a secret gist on your GitHub account. RomM sign-ins and folders
      never leave this device.
    </p>
    {#if editing || sync.status === "locked"}
      <input
        class="field"
        type="password"
        placeholder="Passphrase (leave empty for none)"
        aria-label="Sync passphrase"
        bind:value={passphrase}
        onkeydown={(e) => e.key === "Enter" && save()}
      />
      <div class="actions">
        <button class="btn primary" onclick={save}>{passphrase ? "Use passphrase" : "No passphrase"}</button>
        {#if sync.status !== "locked"}<button class="btn ghost" onclick={() => (editing = false)}>Cancel</button>{/if}
      </div>
    {:else}
      <div class="actions">
        <button class="btn" onclick={() => (editing = true)}>
          {sync.hasPassphrase ? "Change passphrase" : "Encrypt with a passphrase"}
        </button>
        <button class="btn ghost" onclick={pull}>Sync now</button>
      </div>
    {/if}
    {#if sync.message}
      <p class="small" class:error={sync.status === "error" || sync.status === "locked"}>{sync.message}</p>
    {:else if sync.status === "syncing"}
      <p class="muted small">Syncing...</p>
    {:else if sync.status === "synced"}
      <p class="muted small">Synced{sync.hasPassphrase ? ", encrypted" : ""}.</p>
    {/if}
  {/if}
{/if}

<style>
  .toggle {
    display: flex;
    justify-content: space-between;
    align-items: center;
    width: 100%;
    border: 0;
    background: var(--surface);
    border-radius: 10px;
    padding: 12px 14px;
    text-align: left;
  }
  .knob {
    width: 38px;
    height: 22px;
    border-radius: 11px;
    background: var(--surface-2);
    position: relative;
    transition: background 0.15s;
    flex: none;
  }
  .knob::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--muted);
    transition: transform 0.15s, background 0.15s;
  }
  .knob.on {
    background: var(--accent);
  }
  .knob.on::after {
    transform: translateX(16px);
    background: var(--accent-ink);
  }
  .small {
    font-size: 0.85rem;
    margin: 0;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
