<script lang="ts">
  import GridSkeleton from "$lib/ui/GridSkeleton.svelte";
  import { centerSelected } from "$lib/utils/focusMotion";
  import { tick } from "svelte";
  import type { Game } from "$lib/api/api";
  import GameGrid from "$lib/components/GameGrid.svelte";
  import { installStage } from "$lib/state/installs.svelte";
  import { lib } from "$lib/state/state.svelte";
  import { edgeFade } from "$lib/utils/edgeFade";
  import HomeShelf from "./HomeShelf.svelte";

  let { query, onInfo, onBrowse, focusId }: { query: string; onInfo: (g: Game, cover: string | null) => void; onBrowse: () => void; focusId?: string } =
    $props();

  // Home is a playable collection: a ROM must be present and have an installed way to play it.
  const ready = $derived(lib.games.filter((g) => g.downloaded && lib.setups[g.id]?.installed && (!installStage(g.id) || lib.pullingSave[g.id] !== undefined)));
  let selectedId = $state<string | undefined>();

  $effect(() => {
    if (!focusId) return;
    void tick().then(centerSelected);
  });
</script>

{#if (lib.loading && lib.games.length === 0) || lib.setupsLoading}
  <GridSkeleton />
{:else if ready.length === 0}
  <div class="empty">
    <h2>No installed games</h2>
    <p class="muted">Install a game and its way to play to add it here.</p>
    <button class="btn primary" onclick={onBrowse}>Open library</button>
  </div>
{:else if focusId}
  <div class="home-collection" use:edgeFade>
    <GameGrid games={ready} {query} {onInfo} {focusId} home />
  </div>
{:else}
  <HomeShelf games={ready} {query} {onInfo} bind:selectedId />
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
    font-size: var(--font-title);
  }
  p {
    margin: 0 0 8px;
  }
</style>
