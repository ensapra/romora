<script lang="ts">
  import type { Game } from "../api";
  import GameGrid from "../GameGrid.svelte";
  import { lib, loadGames } from "../state.svelte";

  let {
    query,
    source,
    storeNames,
    onInfo,
    onStore,
  }: {
    query: string;
    source: "romm" | "local";
    storeNames: Record<string, string>;
    onInfo: (g: Game, cover: string | null) => void;
    onStore: () => void;
  } = $props();

  const onDevice = $derived(lib.games.filter((g) => g.downloaded).length);
</script>

<section class="apps">
  <div class="apps-head">
    <h3>Installed recomps and emulators</h3>
    <button class="btn ghost small" onclick={onStore}>Store</button>
  </div>
  {#if lib.apps.length === 0}
    <p class="muted">None yet. Install them from the Store, or Romora will when a game needs one.</p>
  {:else}
    <div class="app-row">
      {#each lib.apps as a (a.id)}
        <span class="app"><strong>{storeNames[a.id] ?? a.id}</strong><span class="muted">{a.version}</span></span>
      {/each}
    </div>
  {/if}
</section>

{#if lib.error}
  <div class="empty">
    <p class="error">{lib.error}</p>
    <button class="btn" onclick={() => loadGames(true)}>Try again</button>
  </div>
{:else if lib.loading && lib.games.length === 0}
  <div class="grid-skeleton">
    {#each Array(12) as _}<div class="skeleton"></div>{/each}
  </div>
{:else if lib.games.length === 0}
  <div class="empty">
    <p class="muted">No games found{source === "romm" ? " on your RomM server" : " in your folder"}.</p>
  </div>
{:else}
  <GameGrid games={lib.games} {query} sections {onInfo} />
  <footer class="muted">
    {lib.games.length} games{source === "romm" ? ` · ${onDevice} on this device` : ""}
  </footer>
{/if}

<style>
  .apps {
    background: var(--surface);
    border-radius: var(--radius);
    padding: 14px 16px;
    margin-bottom: 22px;
  }
  .apps-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 6px;
  }
  h3 {
    margin: 0;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }
  .small {
    padding: 6px 10px;
    font-size: 0.85rem;
  }
  .apps p {
    margin: 0;
    font-size: 0.9rem;
  }
  .app-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .app {
    display: inline-flex;
    gap: 8px;
    align-items: baseline;
    background: var(--surface-2);
    border-radius: 999px;
    padding: 6px 12px;
    font-size: 0.88rem;
  }
  .app .muted {
    font-size: 0.78rem;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    padding: 80px 0;
  }
  .grid-skeleton {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 22px 18px;
  }
  .skeleton {
    aspect-ratio: 3 / 4;
    border-radius: var(--radius);
    background: var(--surface);
  }
  footer {
    margin-top: 32px;
    font-size: 0.85rem;
    text-align: center;
  }
</style>
