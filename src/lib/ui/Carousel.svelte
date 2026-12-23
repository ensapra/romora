<script lang="ts" generics="T">
  // Slides shown one at a time, for every slideshow (the Store's banner, an info page's pictures).
  // It slides on by itself, pauses while the player is on it, and is a native scroller, so a phone
  // swipes it. Left and Right on a controller change slides; the arrows and dots are for the mouse.
  // Each slide puts `data-slide-focus` on what the controller focuses.
  import type { Snippet } from "svelte";
  import { tick } from "svelte";
  import Icon from "./Icon.svelte";
  import { controls } from "$lib/input/controls.svelte";
  import { focusItem } from "$lib/input/focus";

  let {
    items,
    key,
    label,
    slideLabel,
    slide,
    interval = 6000,
  }: {
    items: T[];
    key: (item: T) => string;
    /** What the whole slideshow is, for screen readers. */
    label: string;
    /** A slide's name, for its dot and for screen readers. */
    slideLabel: (item: T, n: number) => string;
    slide: Snippet<[T, number]>;
    /** Milliseconds between slides when nobody is on it. */
    interval?: number;
  } = $props();

  let track = $state<HTMLElement>();
  let current = $state(0);
  let held = $state(false);

  const reduced = typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;

  /** The slide a controller asked for: it stays the current one while the track glides there,
   * so the slides in between never take its focus away. */
  let target: number | null = null;

  function go(n: number, focus = false) {
    if (!track || !items.length) return;
    const i = (n + items.length) % items.length;
    if (focus) {
      current = i;
      target = Math.round(track.scrollLeft / Math.max(1, track.clientWidth)) === i ? null : i;
      void tick().then(() => focusItem(track?.querySelectorAll<HTMLElement>(":scope > .slide")[i]?.querySelector<HTMLElement>("[data-slide-focus]"), { scroll: false }));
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
  // Slides that drop out (a picture that didn't load) never leave it past the end.
  $effect(() => {
    if (current >= items.length && items.length) go(items.length - 1);
  });

  const slideBy = (by: number) => (items.length > 1 ? { label: "Slides", run: () => go(current + by, true) } : null);

  $effect(() => {
    if (items.length < 2 || held || reduced) return;
    const t = setInterval(() => go(current + 1), interval);
    return () => clearInterval(t);
  });

  /** Go to the next slide (a picture slideshow's click). */
  export function next() {
    go(current + 1, true);
  }
</script>

<section
  class="carousel"
  data-nav-box
  use:controls={{ left: slideBy(-1), right: slideBy(1) }}
  aria-roledescription="carousel"
  aria-label={label}
  onmouseenter={() => (held = true)}
  onmouseleave={() => (held = false)}
  onfocusin={() => (held = true)}
  onfocusout={() => (held = false)}
  ontouchstart={() => (held = true)}
  ontouchend={() => setTimeout(() => (held = false), 4000)}
>
  <div class="track" bind:this={track} onscroll={onScroll}>
    {#each items as item, n (key(item))}
      <article class="slide" aria-roledescription="slide" aria-label="{n + 1} of {items.length}: {slideLabel(item, n)}" inert={n !== current}>
        {@render slide(item, n)}
      </article>
    {/each}
  </div>
  {#if items.length > 1}
    <div class="nav">
      <button class="arrow" tabindex="-1" aria-label="Previous" onclick={() => go(current - 1)}><Icon name="left" size="1.25em" weight={2.2} /></button>
      <div class="dots">
        {#each items as item, n (key(item))}
          <button class="dot" tabindex="-1" class:on={n === current} aria-label="Show {slideLabel(item, n)}" aria-current={n === current} onclick={() => go(n)}></button>
        {/each}
      </div>
      <button class="arrow" tabindex="-1" aria-label="Next" onclick={() => go(current + 1)}><Icon name="right" size="1.25em" weight={2.2} /></button>
    </div>
  {/if}
</section>

<style>
  .carousel {
    position: relative;
    height: 100%;
    overflow: hidden;
    border-radius: inherit;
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
    box-shadow: 0 0 4px color-mix(in srgb, var(--media-black) 40%, transparent);
    transition: width 0.25s, background 0.25s;
  }
  .dot.on {
    width: 22px;
    background: var(--media-white);
  }
  /* Phones: swipe to change; the dots sit centred at the foot. */
  @media (max-width: 600px) {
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
