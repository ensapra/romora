<script lang="ts">
  import ConsoleBar from "./ConsoleBar.svelte";
  import type { Snippet } from "svelte";
  import { api, type Game } from "./api";
  import GameCard from "./GameCard.svelte";
  import { askDownload, cardJob, installStage, jobFor, lib, playGame, removeGame, toggleDownload } from "./state.svelte";
  import { prefs } from "./prefs.svelte";
  import { byRecentPlay } from "./order";

  let {
    games,
    query,
    sections = false,
    between,
    onInfo,
    home = false,
    focusId,
  }: {
    games: Game[];
    query: string;
    /** Split into "Ready to play" and "Not on this device", the latter by console. */
    sections?: boolean;
    /** Shown between the two sections. */
    between?: Snippet;
    onInfo: (g: Game, cover: string | null) => void;
    home?: boolean;
    focusId?: string;
  } = $props();

  /** Plays a game whose way to play is chosen and installed; otherwise opens its options to pick one. */
  async function open(g: Game, cover: string | null) {
    const stopped = lib.installs[g.id]?.problem;
    if (stopped) {
      lib.biosHelp = { gameId: g.id, game: g.name, missing: stopped };
      return;
    }
    const choice = await api.gameChoice(g.id).catch(() => null);
    if (choice && lib.apps.some((a) => a.id === choice)) playGame(g);
    else onInfo(g, cover);
  }
  /** "Port" or "Emu" once the game and the way it plays are both on this device. */
  function tagFor(g: Game): "Port" | "Emu" | null {
    const s = lib.setups[g.id];
    if (!g.downloaded || !s?.installed) return null;
    return s.kind === "emulator" ? "Emu" : "Port";
  }
  const style = $derived(
    `--art-ratio: ${prefs.homeArtShape === "square" ? "1 / 1" : "3 / 4"}; --per-row: ${prefs.perRow}`,
  );

  const shown = $derived(
    byRecentPlay(games.filter((g) => g.name.toLowerCase().includes(query.trim().toLowerCase()))),
  );
  /** Playable now: the ROM and an installed way to play, with nothing still installing. */
  const playable = (g: Game) => g.downloaded && !!lib.setups[g.id]?.installed && (!installStage(g.id) || lib.pullingSave[g.id] !== undefined);
  const ready = $derived(shown.filter(playable));
  /** The ROM is here but it can't be played yet (no emulator or port, or still setting up). */
  const needsSetup = $derived(shown.filter((g) => g.downloaded && !playable(g)));
  const rest = $derived(shown.filter((g) => !g.downloaded));
  /** Games not on this device, one group per console, consoles in name order. */
  const byConsole = $derived.by(() => {
    const groups = new Map<string, Game[]>();
    for (const g of rest) groups.set(g.platform, [...(groups.get(g.platform) ?? []), g]);
    return [...groups]
      .map(([slug, list]) => ({ slug, name: list[0].platform_name, count: list.length, list }))
      .sort((a, b) => a.name.localeCompare(b.name));
  });
  const sectionId = (slug: string) => `console-${slug}`;
</script>

{#if shown.length === 0 && query}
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

{#if sections}
  {#if ready.length}
    <h3 class="section section-title focus-hide">Ready to play <span class="count">{ready.length}</span></h3>
    {@render grid(ready)}
  {/if}
  {#if needsSetup.length}
    <h3 class="section section-title focus-hide">Needs a way to play <span class="count">{needsSetup.length}</span></h3>
    {@render grid(needsSetup)}
  {/if}
  {@render between?.()}
  {#if rest.length}
    <h3 class="section section-title focus-hide">Not on this device <span class="count">{rest.length}</span></h3>
    {#if byConsole.length > 1}
      <div class="focus-hide bar-wrap"><ConsoleBar consoles={byConsole} {sectionId} /></div>
      {#each byConsole as c (c.slug)}
        <section class="group" id={sectionId(c.slug)} aria-label={c.name}>
          <h4 class="console-head focus-hide">{c.name}<span class="count">{c.count}</span></h4>
          {@render grid(c.list)}
        </section>
      {/each}
    {:else}
      {@render grid(rest)}
    {/if}
  {/if}
{:else}
  {@render grid(shown)}
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(var(--per-row, 6), minmax(0, 1fr));
    gap: 22px 18px;
    /* "Adapt" cards differ in height; they line up on their bottom edge, like boxes on a shelf. */
    align-items: end;
  }
  .home-card { min-width: 0; }
  .bar-wrap { display: contents; }
  /* Options open: every grid joins one column, so the gaps between them match the gaps inside. */
  :global(.home-focused) .group + .group,
  :global(.home-focused) .group,
  :global(.home-focused :is(.grid, .between) + .group) { margin-top: 14px; }
  :global(.home-focused) .grid ~ .section + .grid { margin-top: 14px; }
  /* The rail's column is a card plus the selected card's extra width. Other cards sit on its right
     edge, next to the panel; the selected one fills it. */
  :global(.home-focused .home-grid) {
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
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, #000 var(--fade-above), #000 calc(100% - var(--fade-below)), transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0, #000 var(--fade-above), #000 calc(100% - var(--fade-below)), transparent 100%);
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
      -webkit-mask-image: linear-gradient(to right, transparent 0, #000 var(--fade-left, 0px), #000 calc(100% - var(--fade-right, 0px)), transparent 100%);
      mask-image: linear-gradient(to right, transparent 0, #000 var(--fade-left, 0px), #000 calc(100% - var(--fade-right, 0px)), transparent 100%);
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
  .grid + .section,
  :global(.between) + .section {
    margin-top: 34px;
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
  .console-head {
    display: flex;
    align-items: baseline;
    gap: 10px;
    margin: 0 0 12px;
    font-size: 1.05rem;
    font-weight: 700;
  }
  .console-head .count {
    color: var(--faint);
    font-size: 0.85rem;
    font-weight: 500;
  }
  .none {
    padding: 40px 0;
    text-align: center;
  }
</style>
