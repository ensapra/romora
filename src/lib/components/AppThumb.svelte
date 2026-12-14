<script lang="ts">
  import { picture } from "$lib/api/api";
  // A small square picture for a row: a port's box art, an emulator's icon (both as on their tiles),
  // or a game's cover on a blurred copy of itself. A letter when there is nothing to show.
  import type { StoreItem } from "$lib/api/api";
  import StoreArt from "./StoreArt.svelte";

  let { item, cover = null, name }: { item?: StoreItem; cover?: string | null; name: string } = $props();
</script>

<span class="app-thumb">
  {#if item}
    <StoreArt {item} ribbon={false} tall={item.kind !== "emulator"} />
  {:else if cover}
    <img class="blur" src={picture(cover)} alt="" aria-hidden="true" />
    <img class="cover" src={picture(cover)} alt="" />
  {:else}
    <span class="letter">{name.slice(0, 1)}</span>
  {/if}
</span>

<style>
  .app-thumb {
    position: relative;
    width: var(--thumb-w, 48px);
    aspect-ratio: 1;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    flex: none;
  }
  .app-thumb > :global(.store-art) {
    position: absolute;
    inset: 0;
    background: none;
  }
  .blur {
    position: absolute;
    inset: -10%;
    width: 120%;
    height: 120%;
    object-fit: cover;
    filter: blur(12px) brightness(0.55);
  }
  .cover {
    position: relative;
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .letter {
    font-weight: 700;
    color: var(--muted);
  }
</style>
