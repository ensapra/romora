<script lang="ts">
  import { onMount } from "svelte";
  import { api, type SaveEntry } from "../api";

  let { query, source }: { query: string; source: "romm" | "local" } = $props();

  let saves = $state<SaveEntry[]>([]);
  let loading = $state(true);
  let error = $state("");

  onMount(async () => {
    try {
      saves = await api.listSaves();
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  });

  const shown = $derived(saves.filter((s) => s.game.toLowerCase().includes(query.trim().toLowerCase())));
  const games = $derived(new Set(saves.map((s) => s.game_id)).size);

  function when(iso: string) {
    const d = new Date(iso);
    const mins = Math.floor((Date.now() - d.getTime()) / 60_000);
    if (mins < 60) return `${Math.max(1, mins)} min ago`;
    if (mins < 60 * 24) return `${Math.floor(mins / 60)} h ago`;
    const days = Math.floor(mins / 1440);
    if (days < 30) return `${days} days ago`;
    return d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
  }

  const kb = (n: number) => (n >= 1024 * 1024 ? `${(n / 1024 / 1024).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);
</script>

<div class="summary">
  <div class="stat">
    <span class="label">Saves on RomM</span>
    <strong>{loading ? "…" : saves.length}</strong>
    <span class="muted">{loading ? "" : `${games} games`}</span>
  </div>
  <div class="stat">
    <span class="label">Latest save</span>
    <strong>{saves[0] ? when(saves[0].updated_at) : "—"}</strong>
    <span class="muted">{saves[0]?.game ?? ""}</span>
  </div>
  <div class="stat">
    <span class="label">Sync</span>
    <strong>When a game closes</strong>
    <span class="muted">Conflicts keep the newest save</span>
  </div>
  <div class="stat">
    <span class="label">Backups on this device</span>
    <strong>0</strong>
    <span class="muted">One is kept before every sync</span>
  </div>
</div>

{#if source !== "romm"}
  <p class="muted note">Save sync needs a RomM server. Connect one in Settings to back up and sync your saves.</p>
{:else if error}
  <p class="error note">{error}</p>
{:else if loading}
  <div class="rows">
    {#each Array(4) as _}<div class="row skeleton"></div>{/each}
  </div>
{:else if saves.length === 0}
  <p class="muted note">No saves on RomM yet. They appear here after you play.</p>
{:else}
  <div class="rows">
    {#each shown as s (s.game_id + s.file_name)}
      <button class="row">
        <span class="game">
          <strong>{s.game}</strong>
          <span class="muted">{s.platform}{s.emulator ? ` · ${s.emulator}` : ""}</span>
        </span>
        <span class="file muted">{s.file_name}</span>
        <span class="size muted">{kb(s.size)}</span>
        <span class="when">{when(s.updated_at)}</span>
      </button>
    {/each}
  </div>
{/if}

<style>
  .summary {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    margin-bottom: 24px;
  }
  @media (max-width: 760px) {
    .summary {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .stat {
    background: var(--surface);
    border-radius: var(--radius);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .label {
    font-size: 0.75rem;
    color: var(--muted);
  }
  .stat strong {
    font-size: 1.15rem;
  }
  .stat .muted {
    font-size: 0.8rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1.5fr) 80px 110px;
    gap: 16px;
    align-items: center;
    text-align: left;
    background: var(--surface);
    border: 2px solid transparent;
    border-radius: 12px;
    padding: 12px 16px;
  }
  .row:hover,
  .row:focus-visible {
    border-color: var(--accent);
    outline: none;
  }
  .row.skeleton {
    height: 58px;
  }
  .game {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .game strong,
  .file {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .game .muted,
  .file,
  .size {
    font-size: 0.82rem;
  }
  .size,
  .when {
    text-align: right;
  }
  @media (max-width: 600px) {
    .row {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .file,
    .size {
      display: none;
    }
  }
  .note {
    padding: 40px 0;
    text-align: center;
  }
</style>
