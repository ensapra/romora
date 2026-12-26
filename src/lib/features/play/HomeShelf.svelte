<script lang="ts">
  import { onMount } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { api, onCatalogChanged, picture, type Details, type Game } from "$lib/api/api";
  import { art } from "$lib/state/artwork.svelte";
  import { playOrShow } from "$lib/state/play.svelte";
  import { byRecentPlay } from "$lib/utils/order";
  import { wallpaperUrls, wallpapersChanged } from "$lib/state/wallpapers.svelte";
  import { artElsewhere, secondScreen } from "$lib/state/secondScreen.svelte";
  import { firstPicture, isWallpaper } from "$lib/utils/firstPicture";
  import HomeCover from "./HomeCover.svelte";
  import { timeAgo } from "$lib/utils/format";
  import Icon from "$lib/ui/Icon.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";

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

  // The other screen shows the game in front here, also before anything is touched.
  $effect(() => { if (selected) secondScreen.picked = selected.id; });

  $effect(() => {
    // The other screen has it (a handheld with two).
    if (artElsewhere()) { wallpaper = null; return; }
    return firstPicture(candidates, isWallpaper, (url) => { wallpaper = url && picture(url); }, picture);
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
      <div class="words">
        <p class="platform">{selected.platform_name}{#if details?.genres.length}{" · "}{details.genres.slice(0, 2).join(" · ")}{/if}</p>
        <h1>{selected.name}</h1>
        <dl>
          {#if details?.minutes_played != null}<div><dt>Played</dt><dd>{new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 }).format(details.minutes_played / 60)} hours</dd></div>{/if}
          {#if selected.last_played}<div><dt>Last played</dt><dd>{timeAgo(selected.last_played)}</dd></div>{/if}
        </dl>
      </div>
    </div>
    {/key}
    <div class="home-collection" aria-label="Games">
      {#each shown as game, place (game.id)}
        <HomeCover {game} {place} selected={selected.id === game.id} onSelect={() => (selectedId = game.id)}
          onCover={(src) => { covers[game.id] = src; }}
          onPlay={(cover) => playOrShow(game, onInfo, cover)} onInfo={(cover) => { selectedId = game.id; onInfo(game, cover); }} />
      {/each}
    </div>
    <div class="actions">
      <!-- For the mouse, touch and keyboard: with a controller, A on the cover plays it. data-id: focus
           left here goes to that cover once a controller hides the button. -->
      <button class="btn primary" data-nav-skip data-id={selected.id} onclick={() => playOrShow(selected, onInfo, covers[selected.id] ?? null)}><Icon name="play" size="14px" />Play</button>
    </div>
  </section>
{:else}
  <EmptyState text="Nothing matches “{query}”." />
{/if}

<style>
  .console-home { display: flex; flex-direction: column; justify-content: flex-end; height: 100%; min-height: 0; }
  .home-backdrop { position: fixed; --above: calc(var(--titlebar, 0px) + var(--previewbar, 0px)); inset: var(--safe-top) 0 0; z-index: -1; overflow: hidden; pointer-events: none; background: var(--bg); }
  .wallpaper { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; object-position: center; }
  .shade { position: absolute; inset: 0; }
  /* The wallpaper stays clear: only soft shade where words lie on it. From the foot, under the covers
     and the hints, and at the top, behind the header (its row ends about 58px down, and its labels are
     at full strength here: Header.svelte). The title has its own (.words). */
  .shade {
    background:
      linear-gradient(to bottom, color-mix(in srgb, var(--bg) 68%, transparent), color-mix(in srgb, var(--bg) 63%, transparent) calc(var(--above) + 54px), color-mix(in srgb, var(--bg) 44%, transparent) calc(var(--above) + 88px), color-mix(in srgb, var(--bg) 24%, transparent) calc(var(--above) + 126px), color-mix(in srgb, var(--bg) 9%, transparent) calc(var(--above) + 168px), transparent calc(var(--above) + 220px)),
      linear-gradient(to top, var(--bg) 3%, color-mix(in srgb, var(--bg) 62%, transparent) 18%, color-mix(in srgb, var(--bg) 36%, transparent) 36%, color-mix(in srgb, var(--bg) 14%, transparent) 54%, transparent 74%);
  }
  .details { flex: 1; display: flex; flex-direction: column; justify-content: flex-end; padding: 24px 12px 10px; min-height: 0; color: var(--text); text-shadow: 0 1px 3px color-mix(in srgb, var(--bg) 55%, transparent), 0 0 20px color-mix(in srgb, var(--bg) 60%, transparent); }
  /* A soft shade out of the corner, as wide as the words need, instead of a darker picture. Its left
     and lower edges are out of sight, off the screen and under the covers. */
  .words { position: relative; isolation: isolate; width: fit-content; }
  .words::before { content: ""; position: absolute; inset: -90px -120px -260px -300px; z-index: -1; background: color-mix(in srgb, var(--bg) 57%, transparent); filter: blur(80px); }
  .platform { font-size: var(--font-xs); text-transform: uppercase; letter-spacing: 0.13em; color: var(--text); margin: 0 0 10px; }
  h1 { font-size: clamp(2rem, 4.5vw, 4.8rem); line-height: 1.05; letter-spacing: -0.035em; max-width: min(700px, 60vw); margin: 0; text-wrap: balance; }
  dl { display: flex; gap: 30px; margin: 14px 0 0; }
  dd { margin: 5px 0 0; font-size: var(--font-small); }
  dt { font-size: var(--font-2xs); text-transform: uppercase; letter-spacing: 0.1em;  color: var(--text); }
  /* From one edge of the screen to the other, so a game leaves by the edge and isn't cut before it. */
  .home-collection { --in: calc(var(--side) + 12px); margin-inline: calc(-1 * var(--side)); display: flex; flex: none; align-items: flex-end; gap: 14px; overflow-x: auto; overflow-y: hidden; scrollbar-width: none; padding: 24px var(--in) 12px; min-height: 0; overscroll-behavior-x: contain; scroll-snap-type: x proximity; scroll-padding-inline: var(--in); }
  .home-collection::-webkit-scrollbar { display: none; }
  .actions { display: flex; flex: none; justify-content: flex-end; align-items: center; padding: 6px 12px 0; }
  /* The hints take its place, so the covers and the title stay where they are. */
  :global(body.pad.hints) .actions { visibility: hidden; margin-top: calc(-1 * var(--hints-room)); }
  .actions .btn { padding: 10px 26px; border-radius: 999px; font-size: var(--font-small); }
  @media (max-width: 600px) {
    .details { padding: 12px 8px 4px; }
    h1 { max-width: 88vw; font-size: clamp(1.7rem, 7vw, 2.8rem); }
    .platform { margin-bottom: 10px; }
    dl { margin-top: 12px; }
    .home-collection { --in: calc(var(--side) + 8px); gap: 12px; }
    .actions { padding-left: 8px; padding-right: 8px; }
  }
  @media (max-height: 550px) {
    .details { padding-top: 8px; padding-bottom: 6px; }
    .platform { margin-bottom: 6px; }
    h1 { font-size: clamp(1.5rem, 3vw, 2.5rem); max-width: 75vw; }
    dl { margin-top: 10px; gap: 24px; }
    dl div { display: flex; align-items: baseline; gap: 8px; }
    dd { margin-top: 0; }
    .home-collection { padding-top: 16px; padding-bottom: 8px; }
    .actions { padding-top: 0; }
  }
  @media (max-height: 450px) { dl { display: none; } }
</style>
