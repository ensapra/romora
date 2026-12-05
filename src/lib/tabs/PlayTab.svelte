<script lang="ts">
  import { tick } from "svelte";
  import type { Game } from "../api";
  import GameGrid from "../GameGrid.svelte";
  import { installStage, lib } from "../state.svelte";
  import { edgeFade } from "../edgeFade";

  let { query, onInfo, onBrowse, focusId }: { query: string; onInfo: (g: Game, cover: string | null) => void; onBrowse: () => void; focusId?: string } =
    $props();

  // Home is a playable collection: a ROM must be present and have an installed way to play it.
  const ready = $derived(lib.games.filter((g) => g.downloaded && lib.setups[g.id]?.installed && !installStage(g.id)));

  $effect(() => {
    if (!focusId) return;
    void tick().then(() => document.querySelector<HTMLElement>("[data-home-card].selected")?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
  });
</script>

{#if (lib.loading && lib.games.length === 0) || lib.setupsLoading}
  <div class="grid-skeleton">
    {#each Array(6) as _}<div class="skeleton"></div>{/each}
  </div>
{:else if ready.length === 0}
  <div class="empty">
    <h2>No installed games</h2>
    <p class="muted">Install a game and its way to play to add it here.</p>
    <button class="btn primary" onclick={onBrowse}>Open library</button>
  </div>
{:else}
  <div class="home-collection" use:edgeFade>
    <GameGrid games={ready} {query} {onInfo} {focusId} home />
  </div>
{/if}

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 90px 0;
    text-align: center;
  }
  .home-collection { min-height: 50vh; }
  h2 {
    margin: 0;
    font-size: 1.3rem;
  }
  p {
    margin: 0 0 8px;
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
</style>
