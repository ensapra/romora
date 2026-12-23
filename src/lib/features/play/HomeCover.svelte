<script lang="ts">
  // A game on Home's shelf: its cover, and the one in front says what the screen shows.
  import { controls } from "$lib/input/controls.svelte";
  import type { Game } from "$lib/api/api";
  import CardActions from "$lib/components/CardActions.svelte";
  import { cardCover } from "$lib/state/cover.svelte";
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
  const cover = cardCover(() => game, () => button);
  $effect(() => { onCover(cover.src); });

  function select() {
    onSelect();
    const rail = button.closest(".home-collection");
    if (!rail) return;
    const b = button.getBoundingClientRect(), r = rail.getBoundingClientRect();
    rail.scrollBy({ left: b.left < r.left + 20 ? b.left - r.left - 20 : b.right > r.right - 20 ? b.right - r.right + 20 : 0,
      behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  }
</script>

<div class="home-card" onfocusin={onSelect} use:controls={{ options: { label: "Info", run: () => { onSelect(); onInfo(cover.src); } } }} class:selected data-home-card data-game-id={game.id}
  style:--cover-height={coverHeight()} style:--cover-ratio={cover.ratio}>
  <button bind:this={button} data-card data-hint="Play" class="cover" aria-label="Play {game.name} (right click for options)"
    title={game.name} onfocus={select} onpointerenter={onSelect}
    onclick={() => { select(); onPlay(cover.src); }}
    oncontextmenu={(event) => { event.preventDefault(); onSelect(); onInfo(cover.src); }}>
    {#if cover.src}<img src={cover.src} alt={game.name} onload={cover.onload} style:object-fit={prefs.artFit === "frame" ? "contain" : "cover"} onerror={cover.onerror} />
    {:else}<span class="fallback">{game.name}</span>{/if}
  </button>
  <div class="corner"><CardActions onInfo={() => { onSelect(); onInfo(cover.src); }} /></div>
</div>

<style>
  .home-card { position: relative; flex: none; scroll-snap-align: start; transition: transform 280ms cubic-bezier(0.2, 0.8, 0.2, 1), opacity 280ms; transform-origin: bottom center; opacity: 0.72; }
  .home-card.selected { z-index: 1; transform: translateY(-6px); opacity: 1; }
  .home-card:hover, .home-card:focus-within { opacity: 1; }
  .cover { display: block; height: min(var(--cover-height), clamp(68px, 29dvh, 300px)); aspect-ratio: var(--cover-ratio); border: 0; padding: 0; border-radius: var(--radius); overflow: hidden; background: var(--surface); transition: box-shadow 280ms; }
  .selected .cover { outline: var(--focus-width) solid var(--accent); outline-offset: var(--focus-gap); box-shadow: var(--focus-glow); }
  img { width: 100%; height: 100%; object-fit: cover; display: block; animation: cover-in 350ms ease-out; }
  @keyframes cover-in { from { opacity: 0; transform: scale(1.04); } to { opacity: 1; transform: scale(1); } }
  .fallback { display: grid; place-items: center; height: 100%; padding: 10px; font-size: var(--font-small); background: linear-gradient(145deg, var(--surface-2), var(--surface)); }
  .corner { position: absolute; top: 0; left: 0; opacity: 0; transition: opacity 0.15s; }
  .home-card:hover .corner, .home-card:focus-within .corner { opacity: 1; }
  @media (max-height: 450px) { .cover { height: min(var(--cover-height), 22dvh); } }
  @media (prefers-reduced-motion: reduce) { .home-card, .cover { transition: none; } img { animation: none; } }
</style>
