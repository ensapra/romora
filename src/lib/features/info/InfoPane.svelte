<script lang="ts" module>
  /** When the last one went away. */
  let gone = -Infinity;
</script>

<script lang="ts">
  import { picture } from "$lib/api/api";
  // The one details window: the side pane an opened game, port or emulator shows in, beside the
  // rail of its list. On top its picture, wide and sharp, with the name, the details and the main
  // action on it; scrolled down, only a slim bar with Back and the name stays. Below it a pair of
  // equal columns, then a main and a side column. GameInfo and AppInfo only fill the parts, so a
  // change to the look here shows in both.
  import type { Snippet } from "svelte";
  import { onDestroy, untrack } from "svelte";
  import { controls } from "$lib/input/controls.svelte";
  import { layer } from "$lib/input/layer";
  import { openLevel } from "$lib/input/layers";
  import { stepRail } from "$lib/state/focus.svelte";
  import { prefs } from "$lib/state/prefs.svelte";
  import BackButton from "$lib/ui/BackButton.svelte";
  import InfoPictures from "./InfoPictures.svelte";
  import { firstPicture, isWallpaper } from "$lib/utils/firstPicture";

  let {
    title,
    backLabel = "Back",
    onClose,
    rail = true,
    id,
    banners = [],
    wallpapers = [],
    pictures = [],
    actions,
    meta,
    facts,
    status,
    pair,
    beside,
    primary,
    asideTitle,
    aside,
  }: {
    title: string;
    backLabel?: string;
    onClose: () => void;
    /** A rail of the list sits on its left (Home, Library, Store). Without one the pane is its
     * own navigation scope and covers the screen on phones. */
    rail?: boolean;
    id?: string;
    /** Wide pictures to try, in order, for the banner; only a large one is shown sharp. */
    banners?: string[];
    /** Any picture of it, blurred in the banner when there is no large one. */
    wallpapers?: string[];
    /** Pictures of it for the slideshow under the main column, each a list of addresses to try. */
    pictures?: string[][];
    actions?: Snippet;
    meta?: Snippet;
    /** Its figures, a `<dt>`/`<dd>` pair each, in a line under the name. */
    facts?: Snippet;
    status?: Snippet;
    /** What matters most, right under the banner: two equal columns, side by side when they fit. */
    pair?: Snippet;
    beside?: Snippet;
    primary: Snippet;
    asideTitle?: string;
    aside?: Snippet;
  } = $props();
  /** On its own it covers the app, over what it was opened from (a port's details over a game's). */
  const level = untrack(() => rail) ? undefined : openLevel();
  const z = level ?? 10;
  /** It takes the place of the one before or after it in the rail: it is there at once, as coming in
   * again would show the list underneath for a moment. */
  const follows = untrack(() => rail) && (!!document.querySelector(".info-pane:not(.alone)") || performance.now() - gone < 50);
  onDestroy(() => { if (rail) gone = performance.now(); });
  let tried = $state(0);
  let shown = $state(false);
  const wall = $derived(prefs.infoWallpaper ? (wallpapers[tried] ?? null) : null);
  let sharp = $state<string | null>(null);
  $effect(() => {
    if (!prefs.infoWallpaper) return void (sharp = null);
    return firstPicture(banners, isWallpaper, (url) => (sharp = url && picture(url)), picture);
  });
  const pictured = $derived(!!sharp || !!wall);

  let pane: HTMLElement;
  let hero: HTMLElement;
  /** The name has scrolled under the bar, so the bar says it. */
  let past = $state(false);
  const scrolled = () => (past = pane.scrollTop > hero.offsetHeight - 110);
  /** Back on the main action, the whole banner shows again. */
  const showBanner = () => pane.scrollTo({ top: 0, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth" });
</script>

<div class="modal-scrim info-scrim" class:follows onclick={onClose} role="presentation" style:z-index={z}></div>
<div class="modal info-pane" data-nav-region class:alone={!rail} class:follows class:pictured data-game-id={id} role="dialog"
  use:layer={{ first: ["[data-primary]", ".actions *"], level, restore: !rail }}
  use:controls={{
    anywhere: true,
    back: { label: "Close", run: onClose },
    options: { run: onClose },
    prev: rail && { label: "Previous, next", run: () => stepRail(-1) },
    next: rail && { run: () => stepRail(1) },
  }}
  aria-label={title} style:z-index={z + 1} bind:this={pane} onscroll={scrolled}>
  <div class="bar" class:past>
    <BackButton class="round" label={backLabel} onclick={onClose} />
    <span class="name" aria-hidden="true">{title}</span>
  </div>
  <header class="hero" bind:this={hero} onfocusin={showBanner}>
    {#if pictured}
      <div class="art" aria-hidden="true">
        {#if sharp}
          <img class="sharp on" src={sharp} alt="" />
        {:else if wall}
          <!-- The next picture if one fails. -->
          <img class="soft" src={picture(wall)} alt="" class:on={shown} onload={() => (shown = true)} onerror={() => tried++} />
        {/if}
      </div>
    {/if}
    <div class="heading">
      <div class="lead">
        <p class="platform">{@render meta?.()}</p>
        <h2>{title}</h2>
        {#if facts}<dl class="facts">{@render facts()}</dl>{/if}
      </div>
      <div class="actions">{@render actions?.()}</div>
    </div>
    {@render status?.()}
  </header>

  {#if pair}
    <div class="pair">
      <div class="column">{@render pair()}</div>
      {#if beside}<div class="column">{@render beside()}</div>{/if}
    </div>
  {/if}
  <div class="options-layout">
    <div class="options-primary">
      {@render primary()}
      <InfoPictures {pictures} {title} />
    </div>
    {#if aside}
      <aside class="side">
        {#if asideTitle}
          <div class="side-head">
            <h3 class="section-title">{asideTitle}</h3>
          </div>
        {/if}
        {@render aside()}
      </aside>
    {/if}
  </div>
</div>

<style>
  .info-scrim {
    background: color-mix(in srgb, var(--bg) 90%, transparent);
    backdrop-filter: blur(8px);
    animation: fade 0.26s ease;
  }
  .info-pane {
    --pad-x: 36px;
    --gap: 24px;
    /* How much of the window the banner takes, and its name's size. */
    --hero: clamp(200px, 42vh, 400px);
    --name: 2.6rem;
    /* Up under the window's own strip, which its banner fills. */
    --above: var(--titlebar, 0px);
    --bar: calc(60px + var(--above));
    inset: 0 0 0 calc(36px + var(--edge) + var(--home-card-width, 180px));
    margin: 0;
    width: auto;
    height: auto;
    max-height: none;
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    padding: 0 var(--pad-x) calc(24px + var(--hints-height));
    scroll-padding: calc(20px + var(--bar)) 0 72px;
    container-type: inline-size;
    overflow-x: hidden;
    /* With the covers beside it (GLIDE in state/focus.svelte.ts). */
    --glide: 0.26s cubic-bezier(.3,.7,.15,1);
    animation: focus-in var(--glide);
    border: 0;
    border-radius: 0;
    background: var(--bg);
    box-shadow: none;
  }
  .info-pane::-webkit-scrollbar-track { margin-top: var(--above); }
  @keyframes focus-in {
    from { opacity: 0; transform: translateX(20px) scale(.985); }
  }
  /* Narrow screens: the list runs in a strip along the top and the pane fills the rest below it. */
  @media (max-width: 800px) {
    .info-pane:not(.alone) {
      position: relative;
      inset: auto;
      flex: 1;
      min-height: 0;
      overflow-y: auto;
      margin: 0 calc(-1 * var(--edge));
      --above: 0px;
      --pad-x: var(--edge);
      --gap: 18px;
      --hero: clamp(170px, 32vh, 280px);
      --name: 1.7rem;
      animation: focus-up var(--glide);
    }
    .info-pane.alone {
      inset: var(--safe-top, 0px) 0 0;
      --pad-x: 16px;
      --name: 1.7rem;
      padding-bottom: calc(16px + var(--safe-bottom, 0px));
    }
  }
  .info-scrim.follows, .info-pane.follows.follows { animation: none; }
  @keyframes focus-up {
    from { opacity: 0; transform: translateY(20px); }
  }

  @media (max-height: 600px) {
    .info-pane { --pad-x: 28px; --gap: 18px; --hero: clamp(170px, 40vh, 240px); --name: 1.9rem; }
  }
  .info-pane:not(.pictured) { --hero: 0px; }

  /* The banner. Its foot melts into the page, darker where the words are, so they read on any picture. */
  .hero { position: relative; flex: none; min-height: calc(var(--hero) + var(--above)); margin: 0 calc(-1 * var(--pad-x)); padding: calc(var(--above) + 64px) var(--pad-x) 0; display: flex; flex-direction: column; justify-content: flex-end; gap: 12px; }
  .art { position: absolute; inset: 0 0 -12px; overflow: hidden; pointer-events: none; -webkit-mask-image: linear-gradient(to right, transparent, var(--media-black) 14%); mask-image: linear-gradient(to right, transparent, var(--media-black) 14%); }
  .art::after { content: ""; position: absolute; inset: 0; background: linear-gradient(to right, color-mix(in srgb, var(--bg) 62%, transparent), transparent 62%), linear-gradient(to top, var(--bg) 3%, color-mix(in srgb, var(--bg) 82%, transparent) 30%, color-mix(in srgb, var(--bg) 40%, transparent) 58%, transparent 82%); }
  .art img { width: 100%; height: 100%; object-fit: cover; object-position: 50% 25%; opacity: 0; }
  .art .on { opacity: 1; animation: arrive 0.45s cubic-bezier(.2,.7,.2,1); }
  .art .soft { filter: blur(24px) saturate(1.15); transform: scale(1.12); transition: opacity 0.5s ease; animation: none; }
  .art .soft.on { opacity: 0.7; }
  @keyframes arrive { from { opacity: 0; transform: scale(1.05); } }
  @media (prefers-reduced-motion: reduce) { .art .on { animation: none; } }

  /* Over the banner only Back; once the name is out of sight, a slim bar with it. */
  .bar { position: sticky; top: 0; z-index: 3; flex: none; height: var(--bar); margin: 0 calc(-1 * var(--pad-x)) calc(-1 * var(--bar) - var(--gap)); padding: var(--above) var(--pad-x) 0 calc(var(--pad-x) - 8px); display: flex; align-items: center; gap: 12px; pointer-events: none; transition: background 0.2s ease, box-shadow 0.2s ease; }
  .bar > :global(.back-button) { pointer-events: auto; width: 40px; height: 40px; margin: 0; padding: 0; display: grid; place-items: center; border-radius: 50%; color: var(--media-white); background: color-mix(in srgb, var(--media-black) 45%, transparent); }
  .bar > :global(.back-button svg) { width: 22px; height: 22px; }
  .bar .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--font-lg); font-weight: 700; opacity: 0; transition: opacity 0.2s ease; }
  .bar.past { background: var(--bg); box-shadow: 0 1px 0 var(--line); pointer-events: auto; }
  .bar.past .name { opacity: 1; }

  .heading { position: relative; display: flex; align-items: flex-end; gap: 14px 28px; }
  .lead { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 8px; text-shadow: 0 0 3px var(--bg), 0 1px 12px var(--bg); }
  h2 { margin: 0; min-width: 0; overflow-wrap: anywhere; font-size: var(--name); font-weight: 750; line-height: 1.06; letter-spacing: -0.025em; text-wrap: balance; }
  .platform { margin: 0; min-width: 0; color: var(--text-2); font-size: var(--font-small); font-weight: 600; }
  .facts { margin: 0; display: flex; flex-wrap: wrap; gap: 4px 24px; font-size: var(--font-small); }
  .facts :global(div) { display: flex; gap: 7px; }
  .facts :global(dt) { color: var(--text-2); }
  .facts :global(dd) { margin: 0; font-weight: 650; }
  .actions { flex: none; display: flex; justify-content: flex-end; align-items: center; gap: 12px; }
  /* The main action is a wide button that says what it does; as wide for every word, in any font. */
  .actions :global(.play-icon) { width: auto; height: 52px; min-width: 168px; padding: 0 18px 0 14px; margin: 0; display: inline-flex; align-items: center; justify-content: center; gap: 10px; border-radius: 999px; font-size: var(--font-lg); font-weight: 700; }

  .pair { display: grid; grid-template-columns: minmax(0, 1fr); gap: 20px 32px; }
  .column { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  /* Side by side on every handheld held sideways, whatever Android's display size; stacked on a phone held upright. */
  @container (min-width: 521px) { .pair { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @container (max-width: 520px) {
    .heading { flex-direction: column; align-items: stretch; }
    .actions > :global(.play-icon) { flex: 1; }
  }
  /* Score and tags on the right of a section title (About). */
  .info-pane :global(.section-tags) { margin-left: auto; display: flex; align-items: center; flex-wrap: wrap; justify-content: flex-end; gap: 6px; font-weight: 400; text-transform: none; letter-spacing: normal; }
  .info-pane :global(.section-tags:empty) { display: none; }

  .options-layout { display: grid; grid-template-columns: minmax(0, 1fr); gap: 24px; }
  @container (min-width: 521px) {
    .options-layout { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 24px 32px; }
  }
  .options-primary, .side { display: flex; flex-direction: column; gap: 16px; min-width: 0; align-self: start; }
  .side-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  /* Every section title the same height, so both columns' sections line up. */
  .info-pane :global(.section-title) { margin: 0; min-height: 28px; display: flex; align-items: center; gap: 8px; }

  /* Shared pieces the two fill in, styled once here. */
  .info-pane :global(.pane-tags) { display: flex; flex-wrap: wrap; gap: 6px; }
  .info-pane :global(.pane-section) { display: flex; flex-direction: column; gap: 10px; }
  .info-pane :global(.pane-section > .section-title) { margin: 0; }
  .info-pane :global(.pane-summary) { margin: 0; line-height: 1.55; color: var(--text-2); }
  .info-pane :global(.pane-summary.clamped) { display: -webkit-box; -webkit-line-clamp: 5; line-clamp: 5; -webkit-box-orient: vertical; overflow: hidden; }
  .info-pane :global(.pane-more) { align-self: flex-start; background: none; border: 0; padding: 0; color: var(--accent); font-weight: 600; font-size: var(--font-small); }
  /* One compact card, a line per figure (a game's Activity, a port's Source). */
  .info-pane :global(.pane-card) { list-style: none; display: flex; flex-direction: column; gap: 0; margin: 0; padding: 2px 12px; border-radius: var(--radius-card); background: var(--surface-2); }
  .info-pane :global(.pane-card > *) { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; padding: 8px 0; background: none; border-radius: 0; }
  .info-pane :global(.pane-card > * + *) { border-top: 1px solid var(--line); }
  .info-pane :global(.pane-card dt) { font-size: var(--font-caption); color: var(--muted); flex: none; }
  .info-pane :global(.pane-card dd) { margin: 0; font-size: var(--font-body-sm); font-weight: 600; text-align: right; min-width: 0; }
</style>
