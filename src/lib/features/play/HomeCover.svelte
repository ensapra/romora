<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Game } from "$lib/api/api";
  import { art, coverSrc } from "$lib/state/artwork.svelte";
  import { coverHeight, prefs } from "$lib/state/prefs.svelte";

  let { game, selected, onSelect, onPlay, onInfo, onCover }: {
    game: Game;
    selected: boolean;
    onSelect: () => void;
    onPlay: (cover: string | null) => void;
    onInfo: (cover: string | null) => void;
    onCover: (cover: string | null) => void;
  } = $props();
  let button: HTMLButtonElement;
  let card: HTMLDivElement;
  let cover = $state<string | null>(null);
  let visible = $state(false);
  let ratio = $state<number | null>(null);
  const coverRatio = $derived(
    prefs.artFit === "frame" && ratio ? ratio
      : prefs.artFit === "adapt" && ratio ? Math.min(1.6, Math.max(0.55, ratio))
      : prefs.homeArtShape === "square" ? 1 : 3 / 4,
  );
  function measure(event: Event) {
    const image = event.currentTarget as HTMLImageElement;
    if (image.naturalWidth && image.naturalHeight) ratio = image.naturalWidth / image.naturalHeight;
  }

  onMount(() => {
    const observer = new IntersectionObserver(([entry]) => {
      if (entry.isIntersecting) { visible = true; observer.disconnect(); }
    }, { rootMargin: "300px" });
    observer.observe(button);
    const options = () => onInfo(cover);
    card.addEventListener("romora-options", options);
    return () => { observer.disconnect(); card.removeEventListener("romora-options", options); };
  });

  $effect(() => {
    art.version;
    if (!visible) return;
    let active = true;
    cover = coverSrc(game.cover);
    void api.gameCover(game.id).then((path) => {
      if (active) cover = coverSrc(path) ?? cover;
    }).catch(() => {});
    return () => { active = false; };
  });
  $effect(() => { onCover(cover); });

  function select() {
    onSelect();
    const rail = button.closest(".home-collection");
    if (!rail) return;
    const b = button.getBoundingClientRect(), r = rail.getBoundingClientRect();
    rail.scrollBy({ left: b.left < r.left + 20 ? b.left - r.left - 20 : b.right > r.right - 20 ? b.right - r.right + 20 : 0,
      behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  }
</script>

<div bind:this={card} class="home-card" class:selected data-home-card data-game-id={game.id}
  style:--cover-height={coverHeight()} style:--cover-ratio={coverRatio}>
  <button bind:this={button} data-card class="cover" aria-label="Play {game.name} (right click for options)"
    title={game.name} onfocus={select} onpointerenter={onSelect}
    onclick={() => { select(); onPlay(cover); }}
    oncontextmenu={(event) => { event.preventDefault(); onSelect(); onInfo(cover); }}>
    {#if cover}<img src={cover} alt={game.name} onload={measure} style:object-fit={prefs.artFit === "frame" ? "contain" : "cover"} onerror={() => (cover = null)} />
    {:else}<span class="fallback">{game.name}</span>{/if}
  </button>
  <button class="info" tabindex="-1" aria-label="Game info" title="Game info" onfocus={onSelect} onclick={() => { onSelect(); onInfo(cover); }}>ⓘ</button>
</div>

<style>
  .home-card { position: relative; flex: none; transition: transform 180ms ease; transform-origin: bottom center; }
  .home-card.selected { z-index: 1; }
  .cover { display: block; height: var(--cover-height); aspect-ratio: var(--cover-ratio); border: 0; padding: 0; border-radius: var(--radius); overflow: hidden; background: var(--surface); }
  .selected .cover, .cover:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; box-shadow: 0 0 24px color-mix(in srgb, var(--accent) 25%, transparent); }
  img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .fallback { display: grid; place-items: center; height: 100%; padding: 10px; font-size: var(--font-small); background: linear-gradient(145deg, var(--surface-2), var(--surface)); }
  .info { position: absolute; top: 0; left: 0; border: 0; border-radius: var(--radius) 0 var(--radius) 0; background: var(--scrim); color: var(--media-white); padding: 5px 8px; opacity: 0; }
  .home-card:hover .info, .home-card:focus-within .info { opacity: 1; }
  @media (prefers-reduced-motion: reduce) { .home-card { transition: none; } }
</style>
