<script lang="ts">
  // A game's cover while it installs: the picture in grey, its colours rising over it like water as
  // the game, its way to play and its setup arrive. The words and numbers on top step aside when the
  // options panel beside it says them already.
  import type { Snippet } from "svelte";
  import { scale } from "svelte/transition";
  import { fill, fillOf, watchFill } from "$lib/state/fill.svelte";
  import type { Stage } from "$lib/state/installs.svelte";
  import ProgressRing from "$lib/ui/ProgressRing.svelte";

  let { gameId, stage, paused, starting, quiet, picture }: {
    gameId: string;
    stage: Stage;
    paused: boolean;
    /** Everything is here: its save is coming and then it starts. */
    starting: boolean;
    quiet: boolean;
    picture: Snippet;
  } = $props();

  // Shared with the options panel (fill.svelte.ts), so both always match.
  $effect(() => watchFill(gameId));
  const level = $derived.by(() => {
    const { r, g, b } = fillOf(gameId);
    return (r + g + b) / 3;
  });
  /** How far the ring is round: the current step's progress (setup has no %, so its fill). */
  const ring = $derived(stage.pct ?? [stage.red, stage.green, stage.blue][stage.step]);
  /** Every step is full: no ring or counter, the cover just pops into "ready". */
  const done = $derived(stage.red >= 1 && stage.green >= 1 && stage.blue >= 0.999);

  /**
   * A clip path filled to `v` (0..1) with a wavy top. The waterline travels from one wave height
   * below the card (empty) to one wave height above it (full), so the whole wave stays visible
   * as it rises and only leaves the card at 100%, instead of being cut off by the top edge.
   */
  function liquid(v: number) {
    if (v <= 0.001) return "inset(100% 0 0 0)";
    if (v >= 0.999) return "inset(0 0 0 0)";
    const amp = 5;
    const top = (1 - v) * 100;
    const lift = (1 - v) * 2 * amp - amp; // +amp when empty, -amp when full
    const pts: string[] = [];
    for (let i = 0; i <= 16; i++) {
      const y = lift + amp * Math.sin((i / 16) * Math.PI * 3 + fill.phase);
      pts.push(`${(i / 16) * 100}% calc(${top.toFixed(2)}% + ${y.toFixed(2)}px)`);
    }
    return `polygon(${pts.join(", ")}, 100% 100%, 0% 100%)`;
  }
</script>

<span class="install-art">
  <span class="grayscale">{@render picture()}</span>
  <span style:clip-path={liquid(level)}>{@render picture()}</span>
</span>
{#if !quiet}
  {#if stage.problem}
    <!-- The ring and the fill show progress; only a problem needs words. -->
    <span class="problem"><span>{stage.label}</span></span>
    <span class="fix">What's missing?</span>
  {:else if !done}
    <span class="middle" out:scale={{ duration: 180, start: 0.6 }}>
      <ProgressRing value={ring} />
      {#if stage.pct !== null}<span class="pct">{Math.floor(stage.pct * 100)}%</span>{/if}
    </span>
    {#if !starting}<span class="toggle">{paused ? "Resume" : "Pause"}</span>{/if}
  {/if}
{/if}

<style>
  .install-art, .install-art > span { position: absolute; inset: 0; }
  .install-art :global(img), .install-art :global(.placeholder) { filter: none; opacity: 1; }
  .install-art :global(.placeholder) { background: linear-gradient(150deg, var(--step-setup), var(--step-app)); color: var(--media-white); }
  .grayscale { filter: grayscale(1); }
  .middle { position: absolute; inset: 0 0 34px 0; display: grid; place-items: center; pointer-events: none; }
  .middle > :global(*) { grid-area: 1 / 1; }
  .pct { font-weight: 700; font-size: var(--font-small); color: var(--media-white); text-shadow: 0 1px 6px var(--media-black); }
  .problem, .fix { position: absolute; border-radius: 999px; color: var(--media-white); font-size: var(--font-xs); font-weight: 600; }
  .problem { left: 8px; right: 8px; bottom: 8px; display: flex; padding: 6px 10px; background: color-mix(in srgb, var(--danger) 82%, var(--media-black)); }
  .problem span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .fix { top: 8px; right: 8px; padding: 4px 9px; background: color-mix(in srgb, var(--scrim-ink) 72%, transparent); }
  .toggle { position: absolute; top: 8px; right: 10px; color: var(--media-muted); font-size: var(--font-caption); text-shadow: 0 1px 4px var(--media-black); opacity: 0; transition: opacity 0.15s; }
  :global(button:hover) > .toggle { opacity: 1; }
</style>
