<script lang="ts">
  import type { Game } from "./api";
  import GameCard from "./GameCard.svelte";
  import { cancel } from "./cancel";
  import { downloadGame, lib, removeGame } from "./state.svelte";

  let {
    games,
    query,
    chips = true,
    onInfo,
  }: {
    games: Game[];
    query: string;
    chips?: boolean;
    onInfo: (g: Game, cover: string | null) => void;
  } = $props();

  let platform = $state("all");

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

<div class="grid">
  {#each shown as g (g.id)}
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
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 22px 18px;
  }
  @media (max-width: 600px) {
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
      gap: 16px 12px;
    }
  }
  .none {
    padding: 40px 0;
    text-align: center;
  }
</style>
