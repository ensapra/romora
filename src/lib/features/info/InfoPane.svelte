<script lang="ts">
  // The one details window: the side pane an opened game, port or emulator shows in, beside the
  // rail of its list. Its header (back, name, actions, details line) stays while the rest scrolls;
  // below it, a main column and a side column. GameInfo and AppInfo only fill the parts, so a
  // change to the look here shows in both.
  import type { Snippet } from "svelte";
  import { prefs } from "$lib/state/prefs.svelte";

  let {
    title,
    backLabel = "Back",
    onClose,
    rail = true,
    layer = 10,
    id,
    wallpapers = [],
    actions,
    meta,
    badges,
    status,
    primary,
    asideTitle,
    asideHead,
    aside,
  }: {
    title: string;
    backLabel?: string;
    onClose: () => void;
    /** A rail of the list sits on its left (Home, Library, Store). Without one the pane is its
     * own navigation scope and covers the screen on phones. */
    rail?: boolean;
    /** Stacking: a port's details can open over a game's. */
    layer?: number;
    id?: string;
    /** Pictures to try, in order, for the blurred backdrop (a port's or game's banner). */
    wallpapers?: string[];
    actions?: Snippet;
    meta?: Snippet;
    badges?: Snippet;
    status?: Snippet;
    primary: Snippet;
    asideTitle?: string;
    asideHead?: Snippet;
    aside?: Snippet;
  } = $props();
  let tried = $state(0);
  let shown = $state(false);
  const wall = $derived(prefs.infoWallpaper ? (wallpapers[tried] ?? null) : null);
</script>

<div class="modal-scrim info-scrim" onclick={onClose} role="presentation" style:z-index={layer}></div>
{#if wall}
  <!-- The banner, blurred and dark, behind the pane (not inside it, so it never makes the pane
       scroll); the next picture if one fails. -->
  <div class="wall info-wall" class:alone={!rail} aria-hidden="true" style:z-index={layer}><img src={wall} alt="" class:on={shown} onload={() => (shown = true)} onerror={() => tried++} /></div>
{/if}
<div class="modal info-pane" class:alone={!rail} class:walled={!!wall} data-game-id={id} data-nav-scope={rail ? undefined : ""} role="dialog" aria-label={title} style:z-index={layer + 1}>
  <div class="body">
    <!-- Back sits beside the title only; the details line starts under the title, not the arrow. -->
    <header class="heading">
      <button class="back-arrow" onclick={onClose} aria-label={backLabel} title={backLabel}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m14 6-6 6 6 6M8 12h12" /></svg>
      </button>
      <h2>{title}</h2>
      <div class="actions">{@render actions?.()}</div>
      <div class="metadata">
        <p class="platform">{@render meta?.()}</p>
        <div class="metadata-badges">{@render badges?.()}</div>
      </div>
    </header>
    {@render status?.()}
  </div>

  <div class="options-layout">
    <div class="options-primary">{@render primary()}</div>
    {#if aside}
      <aside class="side">
        {#if asideTitle}
          <div class="side-head">
            <h3 class="section-title">{asideTitle}</h3>
            {@render asideHead?.()}
          </div>
        {/if}
        {@render aside()}
      </aside>
    {/if}
  </div>
</div>

<style>
  .info-scrim {
    background: rgba(6, 7, 10, 0.38);
    backdrop-filter: blur(8px);
    animation: fade 0.28s ease;
  }
  .info-pane {
    --pad-top: 28px;
    --pad-x: 28px;
    --gap: 20px;
    inset: var(--titlebar, 0px) 0 0 max(calc(64px + var(--home-card-width, 180px)), calc((100vw - 1320px) / 2 + 64px + var(--home-card-width, 180px)));
    margin: 0;
    width: auto;
    height: auto;
    max-height: none;
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    padding: var(--pad-top) var(--pad-x) 28px;
    container-type: inline-size;
    overflow-x: hidden;
    animation: focus-in 0.38s cubic-bezier(.22,.75,.2,1);
    border: 0;
    border-left: 1px solid var(--line);
    border-radius: 0;
    background: color-mix(in srgb, var(--surface) 80%, transparent);
    backdrop-filter: blur(22px) saturate(1.2);
    box-shadow: -24px 0 80px color-mix(in srgb, var(--media-black) 28%, transparent);
  }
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
      margin: 0 -28px;
      --pad-top: 16px;
      --pad-x: 20px;
      padding: 16px 20px 24px;
      --gap: 14px;
      border-left: 0;
      border-top: 1px solid var(--line);
      box-shadow: 0 -16px 48px color-mix(in srgb, var(--media-black) 22%, transparent);
      animation: focus-up 0.32s cubic-bezier(.22,.75,.2,1);
    }
    .info-pane.alone {
      inset: var(--safe-top, 0px) 0 0;
      --pad-top: 16px;
      --pad-x: 16px;
      padding: 16px 16px calc(16px + var(--safe-bottom, 0px));
      border-left: 0;
    }
  }
  @media (max-width: 600px) {
    .info-pane:not(.alone) { margin: 0 -14px; --pad-top: 14px; --pad-x: 14px; padding: 14px 14px 20px; }
  }
  @keyframes focus-up {
    from { opacity: 0; transform: translateY(20px); }
  }

  .wall {
    position: fixed;
    inset: var(--titlebar, 0px) 0 0 max(calc(64px + var(--home-card-width, 180px)), calc((100vw - 1320px) / 2 + 64px + var(--home-card-width, 180px)));
    overflow: hidden;
    pointer-events: none;
  }
  @media (max-width: 800px) { .wall { inset: 0; } }
  .wall img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    filter: blur(28px) brightness(0.45) saturate(1.15);
    transform: scale(1.12);
    opacity: 0;
    transition: opacity 0.5s ease;
  }
  .wall img.on { opacity: 1; }
  .info-pane.walled { background: color-mix(in srgb, var(--surface) 45%, transparent); }
  .walled .body { background: color-mix(in srgb, var(--surface) 45%, transparent); }
  /* Title, back, actions and details stay put; the rest scrolls under them. */
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    position: sticky;
    top: calc(-1 * var(--pad-top));
    z-index: 3;
    margin: calc(-1 * var(--pad-top)) calc(-1 * var(--pad-x)) 0;
    padding: var(--pad-top) var(--pad-x) 12px;
    background: inherit;
    backdrop-filter: blur(22px);
    box-shadow: 0 1px 0 var(--line);
  }
  .heading { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; grid-template-areas: "back title actions" ". meta meta"; align-items: center; column-gap: 12px; row-gap: 8px; }
  .heading > .back-arrow { grid-area: back; }
  /* Trimmed to the letters (cap height to baseline), so the title's middle is the arrow's middle. */
  h2 { grid-area: title; margin: 0; min-width: 0; overflow-wrap: anywhere; font-size: 1.8rem; line-height: 1.1; letter-spacing: -0.01em; text-box: trim-both cap alphabetic; }
  .actions { grid-area: actions; display: flex; align-items: center; gap: 8px; min-height: 44px; }
  .metadata { grid-area: meta; display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .platform { margin: 0; flex-shrink: 0; color: var(--muted); font-size: var(--font-small); }
  .metadata-badges { margin-left: auto; display: flex; align-items: center; justify-content: flex-end; flex-wrap: wrap; gap: 8px; min-width: 0; }
  .metadata-badges:empty { display: none; }

  .options-layout { display: grid; grid-template-columns: minmax(0, 1fr); gap: 24px; }
  @container (min-width: 560px) {
    .options-layout { grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr); }
  }
  .options-primary, .side { display: flex; flex-direction: column; gap: 16px; min-width: 0; align-self: start; }
  .side-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  /* Every section title the same height, so both columns' sections line up. */
  .info-pane :global(.section-title) { margin: 0; min-height: 28px; display: flex; align-items: center; gap: 8px; }

  /* Shared pieces the two fill in, styled once here. */
  .info-pane :global(.pane-tags) { display: flex; flex-wrap: wrap; gap: 6px; }
  .info-pane :global(.pane-tag) { padding: 4px 10px; border-radius: 999px; background: var(--surface-2); font-size: var(--font-caption); color: var(--muted); }
  .info-pane :global(.pane-tag.accent) { color: var(--accent); font-weight: 600; }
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
