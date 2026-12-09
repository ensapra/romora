<script lang="ts">
  import Chevron from "$lib/ui/Chevron.svelte";
  // The Store's banner: new and trending ports and emulators, one slide at a time. It slides on by
  // itself, pauses while the player is on it, and is a native scroller, so a phone swipes it.
  import type { StoreItem } from "$lib/api/api";
  import StoreArt from "$lib/components/StoreArt.svelte";
  import { famousCovers } from "$lib/state/coverUrls.svelte";
  import { lib } from "$lib/state/state.svelte";
  import { gameCover, wantCovers } from "$lib/state/gameCovers.svelte";
  import { appIcon, appIconFailed } from "$lib/state/appIcons.svelte";
  import { consoleName } from "$lib/utils/consoles";
  import { focusItem, onAction } from "$lib/state/gamepad.svelte";
  import { onMount, tick } from "svelte";

  /** The player's games an emulator plays, for its slide. */
  const yours = (i: StoreItem) => lib.games.filter((g) => i.systems.includes(g.platform));
  $effect(() => {
    wantCovers(slides.filter((s) => s.item.kind === "emulator").flatMap((s) => yours(s.item).slice(0, 6)));
  });
  import { kindLabel } from "$lib/utils/ports";

  let {
    slides,
    forLine,
    installed,
    canInstall,
    onOpen,
    onInstall,
  }: {
    slides: { item: StoreItem; tag: "New" | "Trending" }[];
    forLine: (i: StoreItem) => string;
    installed: (id: string) => boolean;
    canInstall: boolean;
    onOpen: (id: string) => void;
    onInstall: (item: StoreItem) => void;
  } = $props();

  let track = $state<HTMLElement>();
  let current = $state(0);
  let held = $state(false);

  const reduced = typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;

  /** The slide a controller asked for: it stays the current one while the track glides there,
   * so the slides in between never take its focus away. */
  let target: number | null = null;

  function go(n: number, focus = false) {
    if (!track || !slides.length) return;
    const i = (n + slides.length) % slides.length;
    if (focus) {
      current = i;
      target = Math.round(track.scrollLeft / Math.max(1, track.clientWidth)) === i ? null : i;
      void tick().then(() => focusItem(track?.querySelectorAll<HTMLElement>(".open")[i], { preventScroll: true, visible: true }));
    }
    track.scrollTo({ left: i * track.clientWidth, behavior: reduced ? "auto" : "smooth" });
  }
  function onScroll() {
    if (!track) return;
    const at = Math.round(track.scrollLeft / Math.max(1, track.clientWidth));
    if (target !== null) {
      if (at === target) target = null;
      return;
    }
    current = at;
  }

  // Left and right on a slide go to the previous and next slide (the arrows and dots are for the mouse).
  onMount(() =>
    onAction((a) => {
      if ((a !== "left" && a !== "right") || !track?.contains(document.activeElement)) return;
      go(current + (a === "left" ? -1 : 1), true);
      return true;
    }),
  );

  $effect(() => {
    if (slides.length < 2 || held || reduced) return;
    const t = setInterval(() => go(current + 1), 6000);
    return () => clearInterval(t);
  });
</script>

{#if slides.length}
  <section
    class="hero"
    aria-roledescription="carousel"
    aria-label="New and trending"
    onmouseenter={() => (held = true)}
    onmouseleave={() => (held = false)}
    onfocusin={() => (held = true)}
    onfocusout={() => (held = false)}
    ontouchstart={() => (held = true)}
    ontouchend={() => setTimeout(() => (held = false), 4000)}
  >
    <div class="track" bind:this={track} onscroll={onScroll}>
      {#each slides as s, n (s.item.id)}
        <article class="slide" aria-roledescription="slide" aria-label="{n + 1} of {slides.length}: {s.item.name}" inert={n !== current}>
          <!-- The whole slide opens the details; the download button installs straight away. -->
          <button class="open" data-item={s.item.id} aria-label="{s.item.name}: details" onclick={() => onOpen(s.item.id)}></button>
          {#if s.item.kind === "emulator"}
            <!-- An emulator: a fan of the player's games it plays (or the console's best-known games)
                 beside its icon over a glow of its own colours, centred where a port's picture sits. -->
            {@const icon = appIcon(s.item)}
            {@const mine = yours(s.item).filter((g) => gameCover(g)).slice(0, 3)}
            {@const covers = mine.length ? mine.map((g) => gameCover(g) as string) : famousCovers(s.item.systems[0] ?? "")}
            <div class="art emu-art">
              {#if icon}<img class="glow" src={icon} alt="" aria-hidden="true" onerror={() => appIconFailed(icon)} />{/if}
              {#if covers.length}
                <span class="fan" aria-hidden="true">
                  {#each covers as src, n (src)}
                    <img class="fan-card" style="--n: {n - (covers.length - 1) / 2}" {src} alt="" onerror={(e) => ((e.currentTarget as HTMLElement).style.display = "none")} />
                  {/each}
                </span>
              {/if}
              <span class="icon-box"><StoreArt item={s.item} ribbon={false} /></span>
            </div>
          {:else if s.item.pictures?.hero}
            <!-- Its source's hero picture fills the slide, with the game's logo on the right. -->
            <img class="art hero-bg" src={s.item.pictures.hero} alt="" aria-hidden="true" />
            {#if s.item.pictures.logo}
              <img class="logo" src={s.item.pictures.logo} alt="" aria-hidden="true" onerror={(e) => ((e.currentTarget as HTMLElement).style.display = "none")} />
            {/if}
          {:else}
            <div class="art"><StoreArt item={s.item} ribbon={false} /></div>
          {/if}
          <div class="shade" class:emu={s.item.kind === "emulator"}></div>
          <div class="text">
            <span class="tag" class:new={s.tag === "New"}>{s.tag}</span>
            <h2>{s.item.name}</h2>
            {#if s.item.kind === "emulator"}
              {@const n = yours(s.item).length}
              <p class="for">{forLine(s.item).replaceAll(" · ", ", ")} emulator{n ? ` · plays your ${n} ${consoleName(yours(s.item)[0].platform)} game${n === 1 ? "" : "s"}` : ""}</p>
            {:else}
              <p class="for">{kindLabel(s.item)} · {forLine(s.item)}</p>
            {/if}
            {#if s.item.description}<p class="desc">{s.item.description}</p>{/if}
            <!-- Download right under the name and what it is. -->
            {#if installed(s.item.id)}
              <span class="ok">Installed</span>
            {:else if canInstall}
              <button class="get" aria-label="Install {s.item.name}" onclick={() => onInstall(s.item)}>
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
                Download
              </button>
            {/if}
          </div>
        </article>
      {/each}
    </div>
    {#if slides.length > 1}
      <div class="nav">
        <button class="arrow" tabindex="-1" aria-label="Previous" onclick={() => go(current - 1)}><Chevron dir="left" /></button>
        <div class="dots">
          {#each slides as s, n (s.item.id)}
            <button class="dot" tabindex="-1" class:on={n === current} aria-label="Show {s.item.name}" aria-current={n === current} onclick={() => go(n)}></button>
          {/each}
        </div>
        <button class="arrow" tabindex="-1" aria-label="Next" onclick={() => go(current + 1)}><Chevron dir="right" /></button>
      </div>
    {/if}
  </section>
{/if}

<style>
  /* One size for every slide, whatever its picture or text. */
  .hero {
    position: relative;
    height: clamp(220px, 26vw, 320px);
    border-radius: calc(var(--radius) + 4px);
    overflow: hidden;
    margin-bottom: 30px;
    background: var(--surface);
  }
  .track {
    display: flex;
    height: 100%;
    overflow-x: auto;
    scroll-snap-type: x mandatory;
    scrollbar-width: none;
    overflow-y: hidden;
    overscroll-behavior-x: contain;
  }
  .track::-webkit-scrollbar {
    display: none;
  }
  .slide {
    position: relative;
    flex: 0 0 100%;
    min-width: 0;
    height: 100%;
    scroll-snap-align: start;
    scroll-snap-stop: always;
    overflow: hidden;
  }
  .art {
    position: absolute;
    inset: 0 0 0 32%;
    pointer-events: none;
    /* Centre the picture between the middle of the fade (half way across) and the right edge. */
    --shot-left: 26.5%;
  }
  .shade {
    pointer-events: none;
  }
  .open {
    position: absolute;
    inset: 0;
    z-index: 1;
    border: 0;
    padding: 0;
    background: transparent;
    cursor: pointer;
  }
  .open:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
    border-radius: inherit;
  }
  .art :global(.store-art) {
    border-radius: 0;
  }
  /* Same region as a port's picture: from the middle of the fade to the right edge. */
  .emu-art {
    inset: 0 0 0 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6%;
  }
  .glow {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 45%;
    aspect-ratio: 1;
    object-fit: contain;
    transform: translate(-50%, -50%) scale(1.8);
    filter: blur(60px) saturate(1.8);
    opacity: 0.4;
  }
  .fan {
    position: relative;
    height: 62%;
    aspect-ratio: 1.15;
  }
  .fan-card {
    position: absolute;
    left: 50%;
    bottom: 0;
    height: 88%;
    aspect-ratio: 3 / 4;
    object-fit: cover;
    border-radius: var(--radius-control);
    box-shadow: 0 12px 30px color-mix(in srgb, var(--media-black) 45%, transparent);
    transform-origin: 50% 110%;
    transform: translateX(calc(-50% + var(--n) * 18%)) rotate(calc(var(--n) * 12deg));
  }
  .icon-box {
    position: relative;
    height: 62%;
    aspect-ratio: 1;
    border-radius: calc(var(--radius) + 4px);
    overflow: hidden;
  }
  .icon-box :global(.store-art) {
    border-radius: inherit;
  }
  /* Same fade as a game card's title: the picture runs dark under the words. */
  .shade {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(90deg, var(--surface) 32%, color-mix(in srgb, var(--surface) 55%, transparent) 50%, transparent 75%),
      linear-gradient(to top, color-mix(in srgb, var(--scrim) 60%, transparent), transparent 45%);
  }
  /* The hero fills the right two thirds and fades in from the left, leaving the words clear. */
  .hero-bg {
    inset: 0 0 0 34%;
    width: 66%;
    height: 100%;
    object-fit: cover;
    -webkit-mask-image: linear-gradient(90deg, transparent, var(--media-black) 40%);
    mask-image: linear-gradient(90deg, transparent, var(--media-black) 40%);
  }
  /* Emulators sit on the plain surface: shade only behind the words, never over the games. */
  .shade.emu {
    background: linear-gradient(90deg, var(--surface) 32%, transparent 48%);
  }
  /* Centred in the same region as a port's picture: from the middle of the fade to the right edge. */
  .logo {
    position: absolute;
    left: 75%;
    top: 50%;
    transform: translate(-50%, -50%);
    height: 45%;
    width: auto;
    max-width: 38%;
    object-fit: contain;
    pointer-events: none;
    filter: drop-shadow(0 6px 18px color-mix(in srgb, var(--media-black) 70%, transparent));
  }
  .text {
    position: absolute;
    left: clamp(20px, 4vw, 44px);
    top: 0;
    bottom: 0;
    width: min(50%, 560px);
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 6px;
    pointer-events: none;
  }
  .get {
    position: relative;
    z-index: 2;
    pointer-events: auto;
    align-self: flex-start;
    margin-top: 6px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 8px 18px 8px 14px;
    border: 0;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-ink);
    font: inherit;
    font-weight: 600;
  }
  .get:hover,
  .get:focus-visible {
    filter: brightness(1.1);
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .get svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .tag {
    align-self: flex-start;
    font-size: var(--font-2xs);
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    padding: 3px 10px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--media-white) 14%, transparent);
    color: var(--media-white);
  }
  .tag.new {
    background: var(--accent);
    color: var(--accent-ink);
  }
  h2 {
    margin: 0;
    font-size: clamp(1.4rem, 3vw, 2.2rem);
    line-height: 1.15;
    overflow-wrap: anywhere;
  }
  .for {
    margin: 0;
    color: var(--muted);
    font-size: var(--font-small);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .desc {
    margin: 0;
    color: var(--text-2);
    font-size: var(--font-body-sm);
    line-height: 1.45;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .ok {
    align-self: flex-start;
    margin-top: 6px;
    color: var(--accent);
    font-weight: 600;
    font-size: var(--font-small);
  }
  .nav {
    position: absolute;
    z-index: 2;
    right: 16px;
    bottom: 14px;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .arrow {
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: 50%;
    background: color-mix(in srgb, var(--media-black) 45%, transparent);
    color: var(--media-white);
    font-size: var(--font-body);
    display: grid;
    place-items: center;
    padding: 0;
  }
  .dots {
    display: flex;
    gap: 6px;
  }
  .dot {
    width: 8px;
    height: 8px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: color-mix(in srgb, var(--media-white) 45%, transparent);
    transition: width 0.25s, background 0.25s;
  }
  .dot.on {
    width: 22px;
    background: var(--media-white);
  }

  /* Phones: the picture fills the slide and the words sit on its faded foot; swipe to change. */
  @media (max-width: 600px) {
    .hero-bg {
      inset: 0;
      width: 100%;
      -webkit-mask-image: none;
      mask-image: none;
    }
    .logo {
      left: 50%;
      top: 28%;
      height: 32%;
      max-width: 70%;
    }
    .hero {
      height: 300px;
    }
    .art {
      inset: 0;
      --shot-left: 0%;
    }
    .emu-art {
      inset: 0 0 45% 0;
    }
    .icon-box {
      height: 78%;
    }
    .fan {
      display: none;
    }
    .shade {
      background: linear-gradient(to bottom, color-mix(in srgb, var(--scrim) 0%, transparent) 25%, color-mix(in srgb, var(--scrim) 75%, transparent) 55%, color-mix(in srgb, var(--scrim) 95%, transparent) 100%);
    }
    .text {
      top: auto;
      left: 16px;
      right: 16px;
      bottom: 40px;
      width: auto;
      justify-content: flex-end;
      color: var(--media-white);
    }
    .for {
      color: #c9ced8;
    }
    .desc {
      display: none;
    }
    .nav {
      left: 0;
      right: 0;
      bottom: 12px;
      justify-content: center;
    }
    .arrow {
      display: none;
    }
  }
</style>
