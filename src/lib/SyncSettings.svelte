<script lang="ts">
  import { github } from "./github.svelte";
  import { pull, setPassphrase, sync } from "./settingsSync.svelte";

  let editing = $state(false);
  let passphrase = $state("");

  async function save() {
    await setPassphrase(passphrase);
    passphrase = "";
    editing = false;
  }
</script>

{#if github.login}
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
