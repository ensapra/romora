<script lang="ts">
  import type { Game } from "../api";
  import GameGrid from "../GameGrid.svelte";
  import { lib } from "../state.svelte";

  let { query, onInfo, onBrowse }: { query: string; onInfo: (g: Game, cover: string | null) => void; onBrowse: () => void } =
    $props();

  const ready = $derived(lib.games.filter((g) => g.downloaded));
</script>

{#if lib.loading && lib.games.length === 0}
  <div class="grid-skeleton">
    {#each Array(6) as _}<div class="skeleton"></div>{/each}
  </div>
{:else if ready.length === 0}
  <div class="empty">
    <h2>Nothing ready to play yet</h2>
    <p class="muted">Download games from your library and they show up here.</p>
    <button class="btn primary" onclick={onBrowse}>Open library</button>
  </div>
{:else}
  <GameGrid games={ready} {query} chips={false} {onInfo} />
{/if}

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 90px 0;
    text-align: center;
  }
  h2 {
    margin: 0;
    font-size: 1.3rem;
  }
  p {
    margin: 0 0 8px;
  }
  .grid-skeleton {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 22px 18px;
  }
  .skeleton {
    aspect-ratio: 3 / 4;
    border-radius: var(--radius);
    background: var(--surface);
  }
</style>
