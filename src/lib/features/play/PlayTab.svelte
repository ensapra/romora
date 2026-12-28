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
  import EmptyState from "$lib/ui/EmptyState.svelte";

  let { query, onInfo, onBrowse, focusId }: { query: string; onInfo: (g: Game, cover: string | null) => void; onBrowse: () => void; focusId?: string } =
    $props();

  // Home is a playable collection: a ROM must be present and have an installed way to play it.
  const ready = $derived(lib.games.filter((g) => g.downloaded && lib.setups[g.id]?.installed && (!installStage(g.id) || lib.pullingSave[g.id] !== undefined)));
  let selectedId = $state<string | undefined>();

  let railOpen = false;
  $effect(() => {
    const opening = !railOpen;
    railOpen = !!focusId;
    if (focusId) void tick().then(() => centerSelected(opening));
  });
</script>

<!-- Only while nothing is known yet: a refresh keeps the shelf, and the game picked on it. -->
{#if (lib.loading && lib.games.length === 0) || !lib.setupsKnown}
  <GridSkeleton />
{:else if ready.length === 0}
  <EmptyState title="No installed games" text="Install a game and its way to play to add it here.">
    <button class="btn primary" onclick={onBrowse}>Open library</button>
  </EmptyState>
{:else if focusId}
  <div class="home-collection" use:edgeFade>
    <GameGrid games={ready} {query} {onInfo} {focusId} home />
  </div>
{:else}
  <HomeShelf games={ready} {query} {onInfo} bind:selectedId />
{/if}

<style>
  .home-collection { min-height: 50vh; }
</style>
