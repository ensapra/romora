<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Game } from "./api";
  import GameCard from "./GameCard.svelte";
  import { cancel } from "./cancel";
  import { downloadGame, lib, removeGame } from "./state.svelte";
  import { artRatio, cardWidth, prefs } from "./prefs.svelte";

  let {
    games,
    query,
    chips = true,
    sections = false,
    between,
    onInfo,
  }: {
    games: Game[];
    query: string;
    chips?: boolean;
    /** Split into "Ready to play" and "Not on this device". */
    sections?: boolean;
    /** Shown between the two sections. */
    between?: Snippet;
    onInfo: (g: Game, cover: string | null) => void;
  } = $props();

  let platform = $state("all");
  let narrow = $state(false);

  $effect(() => {
    const mq = matchMedia("(max-width: 600px)");
    narrow = mq.matches;
    const on = () => (narrow = mq.matches);
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  });

  const style = $derived(
    `--art-ratio: ${artRatio[prefs.artShape]}; --card-min: ${cardWidth(prefs.artSize, prefs.artShape, narrow)}px`,
  );

  const platforms = $derived(
    [...new Map(games.map((g) => [g.platform, g.platform_name])).entries()].sort((a, b) => a[1].localeCompare(b[1])),
  );
  const shown = $derived(
    games.filter(
      (g) =>
        (platform === "all" || g.platform === platform) &&
        g.name.toLowerCase().includes(query.trim().toLowerCase()),
    ),
  );
</script>

{#if chips && platforms.length > 1}
  <nav class="chips" aria-label="Consoles">
    <button class="chip" class:on={platform === "all"} onclick={() => (platform = "all")}>All</button>
    {#each platforms as [slug, name] (slug)}
      <button class="chip" class:on={platform === slug} onclick={() => (platform = slug)}>{name}</button>
    {/each}
  </nav>
{/if}

{#if shown.length === 0 && query}
  <p class="muted none">Nothing matches “{query}”.</p>
{/if}

{#snippet grid(list: Game[])}
  <div class="grid" {style}>
    {#each list as g (g.id)}
      <GameCard
        game={g}
        progress={lib.progress[g.id]}
        onDownload={() => downloadGame(g)}
        onCancel={() => cancel(g.id)}
        onDelete={() => removeGame(g)}
        onInfo={(cover) => onInfo(g, cover)}
      />
    {/each}
  </div>
{/snippet}

{#if sections}
  {@const ready = shown.filter((g) => g.downloaded)}
  {@const rest = shown.filter((g) => !g.downloaded)}
  {#if ready.length}
    <h3 class="section">Ready to play <span>{ready.length}</span></h3>
    {@render grid(ready)}
  {/if}
  {@render between?.()}
  {#if rest.length}
    <h3 class="section">Not on this device <span>{rest.length}</span></h3>
    {@render grid(rest)}
  {/if}
{:else}
  {@render grid(shown)}
{/if}

<style>
  .chips {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding: 2px 2px 6px;
    margin-bottom: 18px;
    scrollbar-width: none;
  }
  .chip {
    border: 0;
    border-radius: 999px;
    padding: 7px 14px;
    background: var(--surface);
    color: var(--muted);
    white-space: nowrap;
    font-size: 0.88rem;
    font-weight: 500;
  }
  .chip.on {
    background: var(--text);
    color: var(--bg);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--card-min, 150px), 1fr));
    gap: 22px 18px;
  }
  @media (max-width: 600px) {
    .grid {
      gap: 16px 12px;
    }
  }
  .section {
    margin: 8px 0 14px;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    font-weight: 600;
  }
  .section span {
    margin-left: 6px;
    color: #4b5263;
  }
  .grid + .section,
  :global(.between) + .section {
    margin-top: 34px;
  }
  .none {
    padding: 40px 0;
    text-align: center;
  }
</style>
