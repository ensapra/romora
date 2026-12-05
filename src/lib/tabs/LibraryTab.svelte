<script lang="ts">
  import type { Game } from "../api";
  import GameGrid from "../GameGrid.svelte";
  import { lib, loadGames } from "../state.svelte";
  import { edgeFade } from "../edgeFade";
  import { tick } from "svelte";

  let {
    query,
    source,
    storeNames,
    onInfo,
    onStore,
    focusId,
  }: {
    query: string;
    source: "romm" | "local";
    storeNames: Record<string, string>;
    onInfo: (g: Game, cover: string | null) => void;
    onStore: () => void;
    /** The game whose options are open: the Library gathers into one column beside them. */
    focusId?: string;
  } = $props();

  $effect(() => {
    if (!focusId) return;
    void tick().then(() => document.querySelector<HTMLElement>("[data-home-card].selected")?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
  });

  const onDevice = $derived(lib.games.filter((g) => g.downloaded).length);
</script>

{#snippet installed()}
  <section class="apps between focus-hide">
    <div class="apps-head">
      <h3 class="section-title">Installed ports and emulators <span class="count">{lib.apps.length}</span></h3>
      <button class="btn ghost small" onclick={onStore}>Store</button>
    </div>
    <div class="apps-card">
      {#if lib.apps.length === 0}
        <p class="muted">None yet. Install them from the Store, or Romora will when a game needs one.</p>
      {:else}
        <div class="app-row">
          {#each lib.apps as a (a.id)}
            <span class="app"><strong>{storeNames[a.id] ?? a.id}</strong><span class="muted">{a.version}</span></span>
          {/each}
        </div>
      {/if}
    </div>
  </section>
{/snippet}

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
  {@render installed()}
  <div class="empty">
    <p class="muted">No games found{source === "romm" ? " on your RomM server" : " in your folder"}.</p>
  </div>
{:else}
  <div class="home-collection library-collection" use:edgeFade>
    <GameGrid games={lib.games} {query} sections between={installed} {onInfo} {focusId} />
  </div>
  <footer class="muted focus-hide">
    {lib.games.length} games{source === "romm" ? ` · ${onDevice} on this device` : ""}
  </footer>
{/if}

<style>
  .apps.between {
    margin-top: 30px;
  }
  .apps-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 8px;
  }
  h3 {
    margin: 0;
  }
  .apps-card {
    background: var(--surface);
    border-radius: var(--radius);
    padding: 14px 16px;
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
