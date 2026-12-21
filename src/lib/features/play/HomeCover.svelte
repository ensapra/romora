<script lang="ts">
  import { onMount } from "svelte";
  import { api, picture, type Game } from "$lib/api/api";
  import { art, coverSrc } from "$lib/state/artwork.svelte";
  import { boxartUrls } from "$lib/state/coverUrls.svelte";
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
  let primary = $state<string | null>(null);
  let fetched = $state(false);
  let failed = $state<string[]>([]);
  // Respect the player's cover first, then ask enabled artwork Addons for box art.
  const cover = $derived(primary && !failed.includes(primary) ? primary
    : fetched ? boxartUrls(game.platform, game.name).map(picture).find((src) => !failed.includes(src)) ?? null : null);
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
    primary = coverSrc(game.cover);
    fetched = false; failed = [];
    void api.gameCover(game.id).then((path) => {
      if (active) primary = coverSrc(path) ?? primary;
    }).catch(() => {}).finally(() => { if (active) fetched = true; });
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
    {#if cover}<img src={cover} alt={game.name} onload={measure} style:object-fit={prefs.artFit === "frame" ? "contain" : "cover"} onerror={() => { if (cover) failed = [...failed, cover]; }} />
    {:else}<span class="fallback">{game.name}</span>{/if}
  </button>
  <button class="info" tabindex="-1" aria-label="Game info" title="Game info" onfocus={onSelect} onclick={() => { onSelect(); onInfo(cover); }}>ⓘ</button>
</div>

<style>
  .home-card { position: relative; flex: none; scroll-snap-align: start; transition: transform 280ms cubic-bezier(0.2, 0.8, 0.2, 1), opacity 280ms; transform-origin: bottom center; opacity: 0.72; }
  .home-card.selected { z-index: 1; transform: translateY(-6px); opacity: 1; }
  .home-card:hover, .home-card:focus-within { opacity: 1; }
  .cover { display: block; height: min(var(--cover-height), clamp(68px, 29dvh, 300px)); aspect-ratio: var(--cover-ratio); border: 0; padding: 0; border-radius: var(--radius); overflow: hidden; background: var(--surface); transition: box-shadow 280ms; }
  .selected .cover, .cover:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; box-shadow: 0 0 24px color-mix(in srgb, var(--accent) 25%, transparent); }
  img { width: 100%; height: 100%; object-fit: cover; display: block; animation: cover-in 350ms ease-out; }
  @keyframes cover-in { from { opacity: 0; transform: scale(1.04); } to { opacity: 1; transform: scale(1); } }
  .fallback { display: grid; place-items: center; height: 100%; padding: 10px; font-size: var(--font-small); background: linear-gradient(145deg, var(--surface-2), var(--surface)); }
  .info { position: absolute; top: 0; left: 0; border: 0; border-radius: var(--radius) 0 var(--radius) 0; background: var(--scrim); color: var(--media-white); padding: 5px 8px; opacity: 0; }
  .home-card:hover .info, .home-card:focus-within .info { opacity: 1; }
  @media (max-height: 450px) { .cover { height: min(var(--cover-height), 22dvh); } }
  @media (prefers-reduced-motion: reduce) { .home-card, .cover { transition: none; } img { animation: none; } }
</style>
