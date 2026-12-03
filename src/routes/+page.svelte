<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import type { Update } from "@tauri-apps/plugin-updater";
  import { findUpdate, installAndRestart } from "$lib/updater";

  type Entry = { id: string; name: string; kind: "recomp" | "emulator"; description?: string };

  let entries = $state<Entry[]>([]);
  let query = $state("");
  let update = $state<Update | null>(null);
  let updating = $state(false);

  const shown = $derived(
    entries.filter((e) => e.name.toLowerCase().includes(query.trim().toLowerCase())),
  );

  onMount(async () => {
    entries = await invoke<Entry[]>("list_catalog").catch(() => []);
    update = await findUpdate();
  });

  async function applyUpdate() {
    if (!update) return;
    updating = true;
    await installAndRestart(update).catch(() => (updating = false));
  }
</script>

<main>
  {#if update}
    <div class="update">
      <span>Romora {update.version} is available</span>
      <button onclick={applyUpdate} disabled={updating}>
        {updating ? "Updating…" : "Update and restart"}
      </button>
    </div>
  {/if}

  <header>
    <img src="/favicon.png" alt="" width="28" height="28" />
    <input
      type="search"
      placeholder="Search games, recomps and emulators"
      bind:value={query}
    />
  </header>

  <ul>
    {#each shown as e (e.id)}
      <li>
        <button class="card">
          <span class="name">{e.name}</span>
          <span class="kind">{e.kind}</span>
        </button>
      </li>
    {:else}
      <li class="empty">Nothing here yet.</li>
    {/each}
  </ul>
</main>

<style>
  :global(:root) {
    --bg: #0b0d12;
    --surface: #151922;
    --text: #e8eaf0;
    --muted: #8a90a2;
    --accent: #6d5cf5;
    color-scheme: dark;
    font-family: Inter, "Segoe UI", system-ui, sans-serif;
    background: var(--bg);
    color: var(--text);
  }
  :global(body) {
    margin: 0;
  }
  main {
    max-width: 960px;
    margin: 0 auto;
    padding: 32px 24px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-bottom: 28px;
  }
  input {
    flex: 1;
    background: var(--surface);
    border: 1px solid transparent;
    border-radius: 12px;
    padding: 12px 16px;
    font: inherit;
    color: inherit;
    outline: none;
  }
  input:focus {
    border-color: var(--accent);
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 12px;
  }
  .card {
    width: 100%;
    text-align: left;
    background: var(--surface);
    border: 2px solid transparent;
    border-radius: 14px;
    padding: 18px;
    color: inherit;
    font: inherit;
    display: flex;
    flex-direction: column;
    gap: 6px;
    cursor: pointer;
  }
  .card:hover,
  .card:focus-visible {
    border-color: var(--accent);
    outline: none;
  }
  .name {
    font-weight: 600;
  }
  .kind,
  .empty {
    color: var(--muted);
    font-size: 0.85rem;
    text-transform: capitalize;
  }
  .update {
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: var(--surface);
    border-radius: 12px;
    padding: 10px 16px;
    margin-bottom: 20px;
  }
  .update button {
    background: var(--accent);
    color: white;
    border: 0;
    border-radius: 8px;
    padding: 8px 14px;
    font: inherit;
    cursor: pointer;
  }
</style>
