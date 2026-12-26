<script lang="ts">
  // A game in a grid (Library, and Home while its options are open): its cover, which plays,
  // downloads or shows it. A dimmed cover isn't on this device yet.
  import { controls } from "$lib/input/controls.svelte";
  import type { Game } from "$lib/api/api";
  import { cardCover } from "$lib/state/cover.svelte";
  import { coverHeight, prefs, type RevealMode } from "$lib/state/prefs.svelte";
  import type { Stage } from "$lib/state/installs.svelte";
  import { removal, removalNote } from "$lib/state/removal.svelte";
  import { lib } from "$lib/state/state.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import { formatBytes } from "$lib/utils/format";
  import CardActions from "./CardActions.svelte";
  import InstallArt from "./InstallArt.svelte";

  let {
    game,
    stage,
    onDownload,
    onOpen,
    paused = false,
    onToggle,
    onDelete,
    onInfo,
    setupMissing = false,
    tag = null,
    hideActions = false,
  }: {
    game: Game;
    /** How the game is set up to play, shown in the cover's corner: "Port" or "Emu". */
    tag?: "Port" | "Emu" | null;
    setupMissing?: boolean;
    hideActions?: boolean;
    /** Where its install stands while downloading or setting up, null otherwise. */
    stage: Stage | null;
    onDownload: () => void;
    /** Click on a game that is here: plays it when it is set up, else shows its options. */
    onOpen: (cover: string | null) => void;
    /** Its download is paused (shown on hover as Resume). */
    paused?: boolean;
    /** Pauses the download, or resumes a paused one. Cancelling lives in the Downloads tab. */
    onToggle: () => void;
    onDelete: () => void;
    onInfo: (cover: string | null) => void;
  } = $props();

  let el: HTMLElement;
  const cover = cardCover(() => game, () => el);
  const downloading = $derived(stage !== null);
  const revealClass = (mode: RevealMode) => (mode === "hover" ? "reveal-hover" : mode === "never" ? "reveal-never" : "");

  function primary() {
    // With options open, a card only picks which game the panel shows.
    if (hideActions || stage?.problem || game.save_only) onOpen(cover.src);
    else if (lib.pullingSave[game.id] !== undefined) return; // its save is coming, then it starts
    else if (downloading) onToggle();
    else if (!game.downloaded) onDownload();
    else onOpen(cover.src);
  }

  const cardLabel = $derived(
    game.save_only ? `${game.name}: only its save is here. See the save`
    : stage?.problem ? "See which BIOS is missing" : downloading ? (paused ? "Resume download" : "Pause download") : game.downloaded ? `Play ${game.name} (right click for options)` : `Download ${game.name}`,
  );

  /** What a press does, for the hints. */
  const hint = $derived(
    hideActions ? "Show" : game.save_only ? "See the save" : stage?.problem ? "What's missing" : downloading ? (paused ? "Resume" : "Pause") : game.downloaded ? (setupMissing ? "Choose how to play" : "Play") : "Download",
  );
</script>

<div class:ready={!!lib.justReady[game.id]} class="card reveal-container fit-{prefs.artFit}" class:missing={!game.downloaded} style:--cover-height={coverHeight()} bind:this={el} use:controls={{ options: hideActions ? null : { label: "Info", run: () => onInfo(cover.src) } }}>
  <button
    class="art"
    data-hint={hint}
    style:aspect-ratio={cover.ratio}
    data-card
    onclick={primary}
    oncontextmenu={(e) => (e.preventDefault(), onInfo(cover.src))}
    title={cardLabel}
    aria-label={cardLabel}
  >
    {#snippet picture()}
      {#if cover.src}
        <img src={cover.src} alt="" loading="lazy" onload={cover.onload} onerror={cover.onerror} />
      {:else}
        <span class="placeholder">{game.name.slice(0, 1)}</span>
      {/if}
    {/snippet}

    {#if stage}
      <InstallArt gameId={game.id} {stage} {paused} starting={lib.pullingSave[game.id] !== undefined} quiet={hideActions} {picture} />
    {:else}
      <span class="cover">{@render picture()}</span>
    {/if}

    {#if game.save_only}
      <!-- No ROM in the library: the card represents the save. -->
      <span class="save-only" aria-hidden="true">
        <Icon name="save" size="13px" />Save only
      </span>
    {:else if downloading || hideActions}
      <!-- The fill above shows the progress; with options open, the panel shows it instead. -->
    {:else if !game.downloaded}
      <span class="overlay">
        <Icon name="download" size="24px" weight={2.4} />
        <span class="size">{formatBytes(game.size)}</span>
      </span>
    {/if}
    <!-- With options open the panel says it all: the cover shows only the art. -->
    {#if !hideActions && (prefs.homeTitleMode !== "never" || prefs.homeConsoleMode !== "never" || (tag && prefs.homeTagMode !== "never"))}
      <span class="cover-details" class:reveal-hover={prefs.homeTitleMode !== "always" && prefs.homeConsoleMode !== "always" && (!tag || prefs.homeTagMode !== "always")}>
        {#if prefs.homeTitleMode !== "never"}<span class="name {revealClass(prefs.homeTitleMode)}" title={game.name}>{game.name}</span>{/if}
        {#if prefs.homeConsoleMode !== "never" || (tag && !downloading && prefs.homeTagMode !== "never")}
        <span class="console-line" class:collapse={prefs.homeConsoleMode !== "always" && (!tag || downloading || prefs.homeTagMode !== "always")}>
          {#if prefs.homeConsoleMode !== "never"}<span class="platform {revealClass(prefs.homeConsoleMode)}">{game.platform_name}</span>{/if}
          {#if tag && !downloading && prefs.homeTagMode !== "never"}<span class="tag {revealClass(prefs.homeTagMode)}" class:port={tag === "Port"} aria-hidden="true">{tag}</span>{/if}
        </span>
        {/if}
      </span>
    {/if}
  </button>

  {#if prefs.homeActionsMode !== "never" && !hideActions}
    <div class="corner" class:always={prefs.homeActionsMode === "always"}>
      <CardActions onInfo={() => onInfo(cover.src)} onRemove={removal(game) ? onDelete : undefined} removeNote={removalNote(game)} />
    </div>
  {/if}
</div>

<style>
  .card { position: relative; display: flex; flex-direction: column; min-width: 0; transition: transform 0.18s ease-out; }
  .art { position: relative; height: var(--cover-height); width: auto; padding: 0; border: 0; border-radius: var(--radius); overflow: hidden; background: var(--surface); transition: box-shadow 0.18s; }
  .art:hover { box-shadow: 0 10px 28px color-mix(in srgb, var(--media-black) 55%, transparent); }
  /* The hover ring is drawn on top of everything on the cover, the corner's buttons included. */
  .card::after { content: ""; position: absolute; inset: 0; z-index: 3; border: 2px solid transparent; border-radius: var(--radius); pointer-events: none; transition: border-color 0.15s; }
  .card:has(.art:hover:not(:focus-visible))::after { border-color: var(--accent); }
  /* The whole card lifts, so the buttons stay attached to the cover's corner. */
  .card:has(.art:hover), .card:has(.art:focus-visible), .card:has(.corner:hover) { transform: scale(1.04); z-index: 1; }
  @media (prefers-reduced-motion: reduce) {
    .card:has(.art:hover), .card:has(.art:focus-visible), .card:has(.corner:hover) { transform: none; }
  }
  /* Just became ready to play: a soft light of the accent round it, that fades. */
  .card.ready { z-index: 1; }
  .card.ready .art { animation: ready 1.4s ease-out; }
  @keyframes ready { 0% { box-shadow: 0 0 0 0 transparent; } 25% { box-shadow: 0 0 32px 4px color-mix(in srgb, var(--accent) 45%, transparent); } 100% { box-shadow: 0 0 40px 8px transparent; } }
  @media (prefers-reduced-motion: reduce) { .card.ready .art { animation: none; } }

  .cover { position: absolute; inset: 0; overflow: hidden; }
  img { width: 100%; height: 100%; object-fit: cover; display: block; transition: filter 0.25s, opacity 0.25s; }
  .placeholder { display: grid; place-items: center; height: 100%; font-size: 2.6rem; font-weight: 700; color: var(--muted); }
  /* Not on this device: the box in muted colours, dimmed into the card. Only the plain cover: while it
     installs, InstallArt's colours rising over grey are its progress. */
  .missing .cover img, .missing .cover .placeholder { filter: saturate(0.6); opacity: 0.45; }
  /* "Keep layout": the whole picture in the card, no bars behind it, with its own round corners. */
  .fit-frame .art { background: transparent; }
  .fit-frame .art:hover { box-shadow: none; }
  .fit-frame .cover, .fit-frame .art :global(.install-art > span) { display: flex; align-items: center; justify-content: center; }
  .fit-frame .art :global(img) { width: auto; height: auto; max-width: 100%; max-height: 100%; object-fit: contain; border-radius: var(--radius); }
  .fit-frame .placeholder { width: 100%; border-radius: var(--radius); background: var(--surface); }

  .overlay { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; background: color-mix(in srgb, var(--scrim-ink) 45%, transparent); color: var(--media-white); filter: drop-shadow(0 1px 3px var(--media-black)); opacity: 0; transition: opacity 0.15s; }
  .art:hover .overlay, .art:focus-visible .overlay { opacity: 1; }
  .size { font-size: var(--font-caption); font-weight: 600; }
  .save-only { position: absolute; top: 8px; left: 8px; z-index: 2; display: inline-flex; align-items: center; gap: 5px; padding: 4px 9px 4px 7px; border-radius: 999px; background: var(--step-setup); color: var(--media-white); font-size: var(--font-xs); font-weight: 700; letter-spacing: 0.02em; box-shadow: 0 2px 8px color-mix(in srgb, var(--media-black) 35%, transparent); }

  .cover-details { position: absolute; bottom: 0; left: 0; right: 0; display: flex; flex-direction: column; padding: 16px 10px 9px; background: var(--cover-foot); color: var(--media-white); text-align: left; pointer-events: none; }
  /* Real titles run long ("The Legend of Zelda: ..."): two lines, then an ellipsis. */
  .name { font-weight: 600; line-height: 1.25; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; overflow-wrap: anywhere; }
  .console-line { display: flex; align-items: center; gap: 6px; min-width: 0; max-height: 1.6em; margin-top: 3px; transition: max-height 0.18s ease-out, margin-top 0.18s ease-out; }
  /* Only shown on hover: it takes no room until then, so the title sits on the bottom edge
     and slides up when the console and tag appear. */
  .console-line.collapse { max-height: 0; margin-top: 0; }
  .reveal-container:hover .console-line.collapse, .reveal-container:focus-within .console-line.collapse { max-height: 1.6em; margin-top: 3px; }
  @media (hover: none) { .reveal-container:active .console-line.collapse { max-height: 1.6em; } }
  .platform { font-size: var(--font-caption); line-height: 1.25; color: var(--media-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  /* How it plays, in the lettering of the Store's "Port". */
  .tag { flex: none; margin-left: auto; margin-right: -10px; padding: 3px 10px 3px 7px; border-radius: var(--radius-xs) 0 0 var(--radius-xs); background: color-mix(in srgb, var(--scrim-ink) 72%, transparent); backdrop-filter: blur(8px); color: var(--media-white); font-size: var(--font-2xs); font-weight: 700; letter-spacing: 0.08em; text-transform: uppercase; }
  .tag.port { color: var(--accent); }

  /* "On hover": a pointer over the card, or keyboard/controller focus on it. A mouse click
     leaves no visible focus, so the buttons don't linger after it. */
  .corner { position: absolute; top: 0; left: 0; z-index: 2; opacity: 0; transition: opacity 0.15s; }
  .card:hover .corner, .card:has(:focus-visible) .corner, .corner.always { opacity: 1; }
</style>
