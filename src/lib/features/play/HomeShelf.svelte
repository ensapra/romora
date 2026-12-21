<script lang="ts">
  import { onMount } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { api, onCatalogChanged, picture, type Details, type Game } from "$lib/api/api";
  import { art } from "$lib/state/artwork.svelte";
  import { playOrShow } from "$lib/state/state.svelte";
  import { byRecentPlay } from "$lib/utils/order";
  import { wallpaperUrls, wallpapersChanged } from "$lib/state/wallpapers.svelte";
  import HomeCover from "./HomeCover.svelte";

  let { games, query, onInfo, selectedId = $bindable() }: {
    games: Game[]; query: string; onInfo: (game: Game, cover: string | null) => void; selectedId?: string;
  } = $props();
  const shown = $derived(byRecentPlay(games.filter((g) => g.name.toLowerCase().includes(query.trim().toLowerCase()))));
  const selected = $derived(shown.find((g) => g.id === selectedId) ?? shown[0]);
  let covers = $state<Record<string, string | null>>({});
  let details = $state<Details | null>(null);
  let wallpaper = $state<string | null>(null);
  const candidates = $derived(selected ? wallpaperUrls({ console: selected.platform, title: selected.name, igdb: selected.igdb }) : []);
  let reducedMotion = $state(false);

  onMount(() => {
    const media = matchMedia("(prefers-reduced-motion: reduce)");
    const update = () => { reducedMotion = media.matches; };
    update();
    media.addEventListener("change", update);
    const stop = onCatalogChanged(wallpapersChanged);
    return () => { media.removeEventListener("change", update); stop(); };
  });

  $effect(() => {
    const urls = candidates;
    let active = true;
    let image: HTMLImageElement | undefined;
    let attempt = 0;
    const next = () => {
      if (!active) return;
      const url = urls[attempt++];
      if (!url) { wallpaper = null; return; }
      image = new Image();
      image.onload = () => {
        if (!active) return;
        if (image && image.naturalWidth >= 960 && image.naturalWidth / image.naturalHeight >= 1.4) wallpaper = picture(url);
        else next();
      };
      image.onerror = next;
      image.src = picture(url);
    };
    next();
    return () => { active = false; if (image) image.onload = image.onerror = null; };
  });

  $effect(() => {
    const game = selected;
    art.version;
    details = null;
    if (!game) return;
    let active = true;
    void api.gameDetails(game.id).then((value) => {
      if (active) details = value;
    }).catch(() => {});
    return () => { active = false; };
  });

  function lastPlayed(seconds: number) {
    return new Date(seconds * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }
</script>

{#if selected}
  <section class="console-home" aria-label="Home">
    <div class="home-backdrop" aria-hidden="true">
      {#if wallpaper}
        {#key wallpaper}<img class="wallpaper" src={wallpaper} alt="" transition:fade={{ duration: reducedMotion ? 0 : 550 }} />{/key}
      {/if}
      <div class="shade"></div>
    </div>
    {#key selected.id}
    <div class="details" in:fly={{ y: reducedMotion ? 0 : 14, duration: reducedMotion ? 0 : 320 }}>
      <p class="platform">{selected.platform_name}{#if details?.genres.length} · {details.genres.slice(0, 2).join(" · ")}{/if}</p>
      <h1>{selected.name}</h1>
      <dl>
        {#if details?.minutes_played != null}<div><dd>{new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 }).format(details.minutes_played / 60)} hours</dd><dt>Played</dt></div>{/if}
        {#if selected.last_played}<div><dd>{lastPlayed(selected.last_played)}</dd><dt>Last played</dt></div>{/if}
      </dl>
    </div>
    {/key}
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
  .console-home { display: flex; flex-direction: column; justify-content: flex-end; height: 100%; min-height: 0; }
  .home-backdrop { position: fixed; inset: calc(var(--titlebar, 0px) + var(--previewbar, 0px) + var(--safe-top)) 0 0; z-index: -1; overflow: hidden; pointer-events: none; background: var(--bg); }
  .wallpaper { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; object-position: center; }
  .shade { position: absolute; inset: 0; }
  .shade { background: linear-gradient(to top, var(--bg) 2%, color-mix(in srgb, var(--bg) 85%, transparent) 25%, transparent 75%), linear-gradient(to right, color-mix(in srgb, var(--bg) 95%, transparent), color-mix(in srgb, var(--bg) 35%, transparent) 55%, transparent); }
  .details { flex: 1; display: flex; flex-direction: column; justify-content: center; padding: 24px 12px 12px; min-height: 0; color: var(--text); text-shadow: 0 2px 18px var(--bg); }
  .platform { font-size: var(--font-xs); text-transform: uppercase; letter-spacing: 0.13em; color: var(--text-2); margin: 0 0 16px; }
  h1 { font-size: clamp(2rem, 4.5vw, 4.8rem); line-height: 1.05; letter-spacing: -0.035em; max-width: min(700px, 60%); margin: 0; text-wrap: balance; }
  dl { display: flex; gap: 30px; margin: 24px 0 0; }
  dd { margin: 0; font-size: var(--font-small); }
  dt { font-size: var(--font-2xs); text-transform: uppercase; letter-spacing: 0.1em; margin-top: 5px; color: var(--muted); }
  .home-collection { display: flex; flex: none; align-items: flex-end; gap: 22px; overflow-x: auto; overflow-y: hidden; scrollbar-width: none; padding: 24px 12px 12px; min-height: 0; overscroll-behavior-x: contain; scroll-snap-type: x proximity; }
  .home-collection::-webkit-scrollbar { display: none; }
  .actions { display: flex; flex: none; justify-content: space-between; align-items: center; padding: 6px 12px 0; }
  .actions button { border: 0; background: transparent; color: var(--text-2); font-size: var(--font-small); padding: 10px 0; transition: color 180ms, transform 180ms; }
  .actions button:last-child { padding: 10px 28px; border-radius: 999px; background: var(--accent); color: var(--accent-ink); font-weight: 700; }
  .actions button:hover { color: var(--text); transform: translateY(-2px); }
  .actions button:last-child:hover { color: var(--accent-ink); }
  .none { text-align: center; padding: 80px 0; }
  @media (max-width: 600px) {
    .details { padding: 12px 8px; }
    h1 { max-width: 95%; font-size: clamp(1.7rem, 7vw, 2.8rem); }
    .platform { margin-bottom: 10px; }
    dl { margin-top: 16px; }
    .home-collection { gap: 16px; padding-left: 8px; padding-right: 8px; }
    .actions { padding-left: 8px; padding-right: 8px; }
  }
  @media (max-height: 550px) {
    .details { padding-top: 8px; padding-bottom: 0; }
    .platform { margin-bottom: 6px; }
    h1 { font-size: clamp(1.5rem, 3vw, 2.5rem); max-width: 75%; }
    dl { margin-top: 10px; gap: 24px; }
    dl div { display: flex; align-items: baseline; gap: 8px; }
    dt { margin-top: 0; }
    .home-collection { padding-top: 16px; padding-bottom: 8px; }
    .actions { padding-top: 0; }
  }
  @media (max-height: 450px) { dl { display: none; } }
  @media (prefers-reduced-motion: reduce) { .actions button { transition: none; } }
</style>
