<script lang="ts">
  import { api, picture, type Details, type Game } from "$lib/api/api";
  import { art } from "$lib/state/artwork.svelte";
  import { snapUrls } from "$lib/state/coverUrls.svelte";
  import { playOrShow } from "$lib/state/state.svelte";
  import { byRecentPlay } from "$lib/utils/order";
  import HomeCover from "./HomeCover.svelte";

  let { games, query, onInfo, selectedId = $bindable() }: {
    games: Game[]; query: string; onInfo: (game: Game, cover: string | null) => void; selectedId?: string;
  } = $props();
  const shown = $derived(byRecentPlay(games.filter((g) => g.name.toLowerCase().includes(query.trim().toLowerCase()))));
  const selected = $derived(shown.find((g) => g.id === selectedId) ?? shown[0]);
  let covers = $state<Record<string, string | null>>({});
  let details = $state<Details | null>(null);
  let screenshot = $state<string | null>(null);
  let failed = $state<string[]>([]);
  const snaps = $derived(selected ? snapUrls(selected.platform, selected.name) : []);
  const backdrop = $derived([screenshot, ...snaps.map(picture), selected ? covers[selected.id] : null].find((src) => src && !failed.includes(src)));

  $effect(() => {
    const game = selected;
    art.version;
    details = null; screenshot = null; failed = [];
    if (!game) return;
    let active = true;
    void api.gameDetails(game.id).then(async (value) => {
      if (!active) return;
      details = value;
      // RomM paths must go through its authenticated picture API.
      for (const path of value.screenshots) {
        const src = path.startsWith("https://") || path.startsWith("data:") ? picture(path) : await api.gamePicture(game.id, path).catch(() => null);
        if (!active) return;
        if (src) { screenshot = src; break; }
      }
    }).catch(() => {});
    return () => { active = false; };
  });

  function lastPlayed(seconds: number) {
    return new Date(seconds * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }
</script>

{#if selected}
  <section class="console-home" aria-label="Home">
    {#if backdrop}<img class="backdrop" src={backdrop} alt="" onerror={() => { if (backdrop) failed = [...failed, backdrop]; }} />{/if}
    <div class="shade"></div>
    <div class="details">
      <p class="platform">{selected.platform_name}{#if details?.genres.length} · {details.genres.slice(0, 2).join(" · ")}{/if}</p>
      <h1>{selected.name}</h1>
      <dl>
        {#if details?.minutes_played != null}<div><dd>{new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 }).format(details.minutes_played / 60)} hours</dd><dt>Played</dt></div>{/if}
        {#if selected.last_played}<div><dd>{lastPlayed(selected.last_played)}</dd><dt>Last played</dt></div>{/if}
      </dl>
    </div>
    <div class="home-collection" aria-label="Games">
      {#each shown as game (game.id)}
        <HomeCover {game} selected={selected.id === game.id} onSelect={() => (selectedId = game.id)}
          onCover={(src) => { covers[game.id] = src; }}
          onPlay={(cover) => playOrShow(game, onInfo, cover)} onInfo={(cover) => { selectedId = game.id; onInfo(game, cover); }} />
      {/each}
    </div>
    <div class="actions">
      <button onclick={() => onInfo(selected, covers[selected.id] ?? null)}>Game options</button>
      <button onclick={() => playOrShow(selected, onInfo, covers[selected.id] ?? null)}>▶ Play</button>
    </div>
  </section>
{:else}
  <p class="none muted">Nothing matches “{query}”.</p>
{/if}

<style>
  .console-home { position: relative; isolation: isolate; display: flex; flex-direction: column; justify-content: flex-end; min-height: 580px; min-height: max(580px, calc(100dvh - var(--titlebar, 0px) - 140px)); margin: -20px -28px -40px; padding: 80px 28px 24px; overflow: hidden; background: var(--bg); }
  .backdrop, .shade { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; z-index: -2; }
  .backdrop { object-fit: cover; object-position: center; }
  .shade { z-index: -1; background: linear-gradient(to top, var(--bg), color-mix(in srgb, var(--bg) 85%, transparent) 12%, transparent 70%), linear-gradient(to right, color-mix(in srgb, var(--bg) 75%, transparent), transparent 85%); }
  .details { flex: 1; display: flex; flex-direction: column; justify-content: center; padding: 0 16px 40px; min-height: 240px; color: var(--media-white); text-shadow: 0 2px 18px var(--media-black); }
  .platform { font-size: var(--font-xs); text-transform: uppercase; letter-spacing: 0.13em; opacity: 0.8; margin: 0 0 16px; }
  h1 { font-size: clamp(2rem, 4vw, 4rem); line-height: 1.05; letter-spacing: -0.035em; max-width: 650px; margin: 0; text-wrap: balance; }
  dl { display: flex; gap: 30px; margin: 24px 0 0; }
  dd { margin: 0; font-size: var(--font-small); }
  dt { font-size: var(--font-2xs); text-transform: uppercase; letter-spacing: 0.1em; margin-top: 5px; opacity: 0.65; }
  .home-collection { display: flex; align-items: flex-end; gap: 18px; overflow-x: auto; overflow-y: hidden; scrollbar-width: none; padding: 28px 16px 12px; min-height: 0; }
  .home-collection::-webkit-scrollbar { display: none; }
  .actions { display: flex; justify-content: space-between; padding: 6px 16px 0; }
  .actions button { border: 0; background: transparent; color: var(--muted); font-size: var(--font-xs); padding: 8px 0; }
  .actions button:hover { color: var(--text); }
  .actions button:focus-visible { outline: 2px solid var(--accent); outline-offset: 4px; }
  .none { text-align: center; padding: 80px 0; }
  @media (max-width: 600px) {
    .console-home { margin-left: -16px; margin-right: -16px; padding: 40px 16px 24px; min-height: calc(100dvh - var(--titlebar, 0px) - 120px); }
    .details { padding: 0 8px 24px; min-height: 200px; }
    .home-collection { gap: 14px; padding-left: 8px; padding-right: 8px; }
    .actions { padding-left: 8px; padding-right: 8px; }
  }
  @media (max-height: 550px) and (min-width: 601px) {
    .console-home { min-height: 350px; padding-top: 20px; }
    .details { min-height: 130px; padding-bottom: 10px; }
    h1 { font-size: clamp(1.5rem, 4vw, 2.5rem); }
    .home-collection { padding-top: 18px; }
  }
</style>
