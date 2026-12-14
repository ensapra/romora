<script lang="ts">
  import { picture } from "$lib/api/api";
  // The pictures section of the info window (games, ports and emulators alike): a slideshow of
  // what its sources show of it. Each picture is a list of addresses to try in turn; one that
  // never loads drops out, and with none loaded the section stays hidden. Pictures are fetched
  // when first shown, kept in the cache folder.
  import Carousel from "$lib/ui/Carousel.svelte";

  let { pictures, title }: { pictures: string[][]; title: string } = $props();

  /** Which address each picture is on, by its first address. */
  let tried = $state<Record<string, number>>({});
  let loaded = $state<Record<string, boolean>>({});
  /** Pictures with an address left to try, each once (two sources may give the same). */
  const slides = $derived.by(() => {
    const seen = new Set<string>();
    return pictures.filter((alts) => {
      const k = alts[0];
      if (!k || seen.has(k) || (tried[k] ?? 0) >= alts.length) return false;
      seen.add(k);
      return true;
    });
  });
  const shown = $derived(slides.some((alts) => loaded[alts[0]]));
  let carousel = $state<{ next: () => void }>();
</script>

{#if slides.length}
  <section class="pane-section pictures" aria-label="Pictures" hidden={!shown}>
    <h3 class="section-title">Pictures</h3>
    <div class="frame">
      <Carousel bind:this={carousel} items={slides} key={(alts) => alts[0]} label="Pictures of {title}" slideLabel={(_, n) => `Picture ${n + 1}`} interval={5000}>
        {#snippet slide(alts)}
          {@const k = alts[0]}
          <!-- A press shows the next picture; Left and Right go either way. -->
          <button class="shot" data-slide-focus aria-label="Next picture" onclick={() => carousel?.next()}>
            <img
              src={picture(alts[tried[k] ?? 0])}
              alt=""
              class:on={loaded[k]}
              draggable="false"
              onload={() => (loaded[k] = true)}
              onerror={() => (tried[k] = (tried[k] ?? 0) + 1)}
            />
          </button>
        {/snippet}
      </Carousel>
    </div>
  </section>
{/if}

<style>
  .pictures[hidden] {
    display: none;
  }
  .frame {
    aspect-ratio: 16 / 9;
    border-radius: var(--radius-card);
    overflow: hidden;
    background: var(--media-black);
  }
  .shot {
    display: block;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
  }
  .shot:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
    border-radius: inherit;
  }
  .shot img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    opacity: 0;
    transition: opacity 0.3s ease;
  }
  .shot img.on {
    opacity: 1;
  }
</style>
