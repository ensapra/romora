<script lang="ts">
  import { api, type Game, type Storage } from "../api";
  import GameGrid from "../GameGrid.svelte";
  import ImportRoms from "../ImportRoms.svelte";
  import { lib, loadGames } from "../state.svelte";
  import { art } from "../artwork.svelte";
  import { edgeFade } from "../edgeFade";
  import { tick } from "svelte";

  let {
    query,
    source,
    storeNames,
    onInfo,
    onStore,
    focusId,
  }: {
    query: string;
    source: "romm" | "local";
    storeNames: Record<string, string>;
    onInfo: (g: Game, cover: string | null) => void;
    onStore: () => void;
    /** The game whose options are open: the Library gathers into one column beside them. */
    focusId?: string;
  } = $props();

  $effect(() => {
    if (!focusId) return;
    void tick().then(() => document.querySelector<HTMLElement>("[data-home-card].selected")?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
  });

  let storage = $state<Storage | null>(null);
  const onDevice = $derived(lib.games.filter((g) => g.downloaded).length);

  // Recount whenever a game or app is added or removed.
  $effect(() => {
    void onDevice;
    void lib.apps.length;
    void art.version; // the artwork cache may have been cleared
    api.storageUsage().then((s) => (storage = s)).catch(() => {});
  });

  function size(n: number) {
    if (n >= 1e12) return `${(n / 1e12).toFixed(1)} TB`;
    if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
    if (n >= 1e6) return `${Math.round(n / 1e6)} MB`;
    return `${Math.max(0, Math.round(n / 1e3))} KB`;
  }

  const pct = (n: number) => (storage?.total ? `${Math.max(0.5, (n / storage.total) * 100)}%` : "0%");
  const other = $derived(
    storage?.total && storage.free != null ? Math.max(0, storage.total - storage.free - storage.roms - storage.apps - storage.covers) : 0,
  );
</script>

<div class="focus-hide"><ImportRoms onImported={() => loadGames(true)} /></div>

{#if storage}
  <section class="storage focus-hide" aria-label="Storage">
    <div class="legend">
      <span><i class="dot roms"></i>Games <strong>{size(storage.roms)}</strong></span>
      <span><i class="dot apps"></i>Ports and emulators <strong>{size(storage.apps)}</strong></span>
      <span><i class="dot covers"></i>Artwork <strong>{size(storage.covers)}</strong></span>
      {#if storage.free != null}
        <span class="free">{size(storage.free)} free{storage.total ? ` of ${size(storage.total)}` : ""}</span>
      {/if}
    </div>
    {#if storage.total}
      <div class="bar">
        <span class="roms" style="width: {pct(storage.roms)}"></span>
        <span class="apps" style="width: {pct(storage.apps)}"></span>
        <span class="covers" style="width: {pct(storage.covers)}"></span>
        <span class="other" style="width: {pct(other)}"></span>
      </div>
    {/if}
  </section>
{/if}

{#snippet installed()}
  <section class="apps between focus-hide">
    <div class="apps-head">
      <h3 class="section-title">Installed ports and emulators <span class="count">{lib.apps.length}</span></h3>
      <button class="btn ghost small" onclick={onStore}>Store</button>
    </div>
    <div class="apps-card">
      {#if lib.apps.length === 0}
        <p class="muted">None yet. Install them from the Store, or Romora will when a game needs one.</p>
      {:else}
        <div class="app-row">
          {#each lib.apps as a (a.id)}
            <span class="app"><strong>{storeNames[a.id] ?? a.id}</strong><span class="muted">{a.version}</span></span>
          {/each}
        </div>
      {/if}
    </div>
  </section>
{/snippet}

{#if lib.error}
  <div class="empty">
    <p class="error">{lib.error}</p>
    <button class="btn" onclick={() => loadGames(true)}>Try again</button>
  </div>
{:else if lib.loading && lib.games.length === 0}
  <div class="grid-skeleton">
    {#each Array(12) as _}<div class="skeleton"></div>{/each}
  </div>
{:else if lib.games.length === 0}
  {@render installed()}
  <div class="empty">
    <p class="muted">No games found{source === "romm" ? " on your RomM server" : " in your folder"}.</p>
  </div>
{:else}
  <div class="home-collection library-collection" use:edgeFade>
    <GameGrid games={lib.games} {query} sections between={installed} {onInfo} {focusId} />
  </div>
  <footer class="muted focus-hide">
    {lib.games.length} games{source === "romm" ? ` · ${onDevice} on this device` : ""}
  </footer>
{/if}

<style>
  .storage {
    background: var(--surface);
    border-radius: var(--radius);
    padding: 12px 16px;
    margin-bottom: 20px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 20px;
    font-size: 0.85rem;
    color: var(--muted);
  }
  .legend strong {
    color: var(--text);
    margin-left: 4px;
    font-weight: 600;
  }
  .legend .free {
    margin-left: auto;
  }
  .dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    margin-right: 7px;
  }
  .bar {
    display: flex;
    height: 6px;
    border-radius: 3px;
    overflow: hidden;
    background: var(--surface-2);
  }
  .roms {
    background: var(--accent);
  }
  .apps.dot,
  .bar .apps {
    background: #7aa7ff;
  }
  .covers {
    background: #f5c542;
  }
  .other {
    background: var(--faint);
  }
  .apps.between {
    margin-top: 30px;
  }
  .apps-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 8px;
  }
  h3 {
    margin: 0;
  }
  .apps-card {
    background: var(--surface);
    border-radius: var(--radius);
    padding: 14px 16px;
  }
  .small {
    padding: 6px 10px;
    font-size: 0.85rem;
  }
  .apps p {
    margin: 0;
    font-size: 0.9rem;
  }
  .app-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .app {
    display: inline-flex;
    gap: 8px;
    align-items: baseline;
    background: var(--surface-2);
    border-radius: 999px;
    padding: 6px 12px;
    font-size: 0.88rem;
  }
  .app .muted {
    font-size: 0.78rem;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    padding: 80px 0;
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
  footer {
    margin-top: 32px;
    font-size: 0.85rem;
    text-align: center;
  }
</style>
