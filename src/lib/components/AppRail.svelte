<script lang="ts">
  // The list beside an opened port or emulator: the same rail an opened game shows its games in
  // (GameGrid's home-focused styles), with the same tiles as the list it came from.
  import AppTile from "./AppTile.svelte";
  import { appSheet, openApp } from "$lib/state/catalog.svelte";
  import { edgeFade } from "$lib/utils/edgeFade";
  import { lib } from "$lib/state/state.svelte";
  import { centerSelected } from "$lib/utils/focusMotion";
  import { tick } from "svelte";

  // Like the games' rail (Library, Home): the opened one sits in the middle.
  let opening = true;
  $effect(() => {
    void appSheet.id;
    const first = opening;
    opening = false;
    void tick().then(() => centerSelected(first));
  });
</script>

<div class="home-collection" use:edgeFade>
  <div class="grid home-grid">
    {#each appSheet.rail ?? [] as i (i.id)}
      <div class="home-card" data-home-card data-game-id={i.id} class:selected={appSheet.id === i.id}>
        <AppTile railed item={i} installed={lib.apps.some((a) => a.id === i.id)} onclick={() => openApp(i.id, undefined, appSheet.rail ?? undefined)} />
      </div>
    {/each}
  </div>
</div>

<style>
  .home-card { min-width: 0; }
  /* The tile fills its rail slot, so the opened one grows like a game's card; just the picture,
     like the games' rail. */
  .home-card :global(.app-tile) { width: 100%; height: auto; aspect-ratio: 2 / 3; }
  .home-card :global(.app-tile.square) { aspect-ratio: 1; }
  .home-card :global(.app-tile .details) { display: none; }
</style>
