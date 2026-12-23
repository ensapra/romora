<script lang="ts">
  import type { Section } from "$lib/utils/libraryGroups";
  import type { Game } from "$lib/api/api";
  import GameCard from "./GameCard.svelte";
  import { jobFor, toggleDownload } from "$lib/state/downloads.svelte";
  import { askDownload, cardJob, installStage } from "$lib/state/installs.svelte";
  import { playOrShow } from "$lib/state/play.svelte";
  import { removeGame } from "$lib/state/removal.svelte";
  import { lib } from "$lib/state/state.svelte";
  import { coverHeight, prefs } from "$lib/state/prefs.svelte";
  import { byRecentPlay } from "$lib/utils/order";

  let {
    games,
    query,
    groups,
    onInfo,
    home = false,
    focusId,
  }: {
    games: Game[];
    query: string;
    /** Titled sections, already filtered and ordered; without them, one grid of `games`. */
    groups?: Section[];
    onInfo: (g: Game, cover: string | null) => void;
    home?: boolean;
    focusId?: string;
  } = $props();

  /** Plays a game whose way to play is chosen and installed; otherwise opens its options to pick one. */
  const open = (g: Game, cover: string | null) => playOrShow(g, onInfo, cover);
  /** "Port" or "Emu" once the game and the way it plays are both on this device. */
  function tagFor(g: Game): "Port" | "Emu" | null {
    const s = lib.setups[g.id];
    if (!g.downloaded || !s?.installed) return null;
    return s.kind === "emulator" ? "Emu" : "Port";
  }
  const style = $derived(
    `--art-ratio: ${prefs.homeArtShape === "square" ? "1 / 1" : "3 / 4"}; --cover-height: ${coverHeight()}`,
  );

  const shown = $derived(
    byRecentPlay(games.filter((g) => g.name.toLowerCase().includes(query.trim().toLowerCase()))),
  );
  const empty = $derived(groups ? groups.every((g) => g.list.length === 0) : shown.length === 0);
  const sectionId = (id: string) => `group-${id}`;
</script>

{#if empty && query}
  <p class="muted none">Nothing matches “{query}”.</p>
{/if}

{#snippet grid(list: Game[])}
    <div class="grid" class:home-grid={home || !!focusId} {style}>
    {#each list as g (g.id)}
      <div class="home-card" data-home-card data-game-id={g.id} class:selected={focusId === g.id}>
      <GameCard
        game={g}
        {home}
        hideActions={!!focusId}
        stage={installStage(g.id)}
        onDownload={() => askDownload(g)}
        onOpen={(cover) => focusId ? onInfo(g, cover) : open(g, cover)}
        paused={jobFor(cardJob(g.id))?.status === "paused"}
        onToggle={() => toggleDownload(cardJob(g.id))}
        onDelete={() => removeGame(g)}
        onInfo={(cover) => onInfo(g, cover)}
        setupMissing={g.downloaded && !lib.setups[g.id]?.installed}
        tag={tagFor(g)}
      />
      </div>
    {/each}
  </div>
{/snippet}

{#if groups}
  {#each groups as s (s.id)}
    <section class="group" data-nav-section id={sectionId(s.id)} aria-label={s.title}>
      <h3 class="section section-title focus-hide">{s.title} <span class="count">{s.list.length}</span></h3>
      {@render grid(s.list)}
    </section>
  {/each}
{:else}
  {@render grid(shown)}
{/if}

<style>
  .grid {
    display: flex;
    flex-wrap: wrap;
    gap: 22px 18px;
    /* Width follows the artwork; every cover keeps the chosen height. */
    align-items: end;
  }
  .home-card { min-width: 0; }
  /* Options open: every grid joins one column, so the gaps between them match the gaps inside. */
  :global(.home-focused) .group + .group { margin-top: 14px; }
  /* The rail's column is a card plus the selected card's extra width. Other cards sit on its right
     edge, next to the panel; the selected one fills it. */
  /* Shared with AppRail (ports and emulators), so it sets its own display: a rail's own scoped
     grid rule would outrank the phone strip's flex below. */
  :global(.home-focused .home-grid) {
    display: grid;
    grid-template-columns: calc(var(--home-card-width) + 18px);
    gap: 14px;
    width: calc(var(--home-card-width) + 18px);
    align-content: start;
    justify-items: end;
  }
  /* The rail scrolls without a scrollbar: cut-off cards fade out at whichever end has more. */
  :global(.home-focused .home-collection) {
    --fade-above: 0px;
    --fade-below: 0px;
    max-height: calc(100vh - var(--titlebar, 0px) - 150px);
    overflow-y: auto;
    overflow-x: hidden;
    scrollbar-width: none;
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, var(--media-black) var(--fade-above), var(--media-black) calc(100% - var(--fade-below)), transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0, var(--media-black) var(--fade-above), var(--media-black) calc(100% - var(--fade-below)), transparent 100%);
  }
  :global(.home-focused .home-collection::-webkit-scrollbar) { display: none; }
  :global(.home-focused .home-collection[data-more-above]) { --fade-above: 72px; }
  :global(.home-focused .home-collection[data-more-below]) { --fade-below: 72px; }
  :global(.home-focused .home-card) { transition: opacity 220ms ease; }
  /* Use the gap beside the rail for emphasis; the details panel keeps its geometry. */
  :global(.home-focused .home-card) { width: var(--home-card-width); }
  :global(.home-focused .home-card.selected) { width: 100%; }
  /* Room on every side, so a card growing on hover or selection is never cut off; the rail ends
     where the panel starts. */
  :global(.home-focused .home-collection) {
    margin-left: -18px;
    width: calc(100% + 54px);
    padding: 14px 18px;
    box-sizing: border-box;
  }
  /* Narrow screens: one sideways strip of games above the options, fading at the cut-off ends. */
  @media (max-width: 800px) {
    :global(.home-focused .home-collection) {
      display: flex;
      align-items: flex-end;
      gap: 10px;
      min-height: 0 !important;
      max-height: none;
      width: 100%;
      margin-left: 0;
      padding: 4px 0 12px;
      overflow-x: auto;
      overflow-y: hidden;
      -webkit-mask-image: linear-gradient(to right, transparent 0, var(--media-black) var(--fade-left, 0px), var(--media-black) calc(100% - var(--fade-right, 0px)), transparent 100%);
      mask-image: linear-gradient(to right, transparent 0, var(--media-black) var(--fade-left, 0px), var(--media-black) calc(100% - var(--fade-right, 0px)), transparent 100%);
    }
    :global(.home-focused .home-collection[data-more-left]) { --fade-left: 48px; }
    :global(.home-focused .home-collection[data-more-right]) { --fade-right: 48px; }
    :global(.home-focused) .group { display: contents; }
    :global(.home-focused .home-grid) { display: flex; align-items: flex-end; gap: 10px; width: auto; margin: 0 !important; }
    :global(.home-focused .home-card) { flex: none; width: 92px; }
    :global(.home-focused .home-card.selected) { width: 108px; }
  }
  /* Phones on their side have little height: a shorter strip leaves room for the options. */
  @media (max-width: 800px) and (max-height: 500px) {
    :global(.home-focused .home-card) { width: 68px; }
    :global(.home-focused .home-card.selected) { width: 80px; }
  }
  @media (max-width: 600px) {
    .grid {
      gap: 16px 12px;
    }
  }
  .section {
    margin: 8px 0 14px;
  }
  /* Jumps and controller moves stop below the sticky console bar, not under it. */
  .group {
    scroll-margin-top: calc(var(--titlebar, 0px) + 64px);
  }
  .group .grid :global(button) {
    scroll-margin-top: calc(var(--titlebar, 0px) + 72px);
  }
  .group + .group {
    margin-top: 30px;
  }
  .none {
    padding: 40px 0;
    text-align: center;
  }
</style>
