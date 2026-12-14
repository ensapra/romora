<script lang="ts" module>
  /** Covers already fetched this session, by game, so switching tabs never flashes the letter. */
  const loadedCovers = new Map<string, string>();
</script>

<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { scale } from "svelte/transition";
  import { api, type Game } from "$lib/api/api";
  import { art, coverSrc } from "$lib/state/artwork.svelte";
  import { prefs, type RevealMode } from "$lib/state/prefs.svelte";
  import { lib, removal, removalNote, type Stage } from "$lib/state/state.svelte";
  import { fill, fillOf, watchFill } from "$lib/state/fill.svelte";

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
    home = false,
    hideActions = false,
  }: {
    game: Game;
    /** How the game is set up to play, shown in the cover's corner: "Port" or "Emu". */
    tag?: "Port" | "Emu" | null;
    setupMissing?: boolean;
    /** Uses the shared Home customization preferences rather than Library card controls. */
    home?: boolean;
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
  let cover = $state<string | null>(null);
  let confirmDelete = $state(false);
  let coverRequest = 0;
  let coverWatch: IntersectionObserver | null = null;
  let coverVersion = art.version;

  const downloading = $derived(stage !== null);
  /** The cover's own width / height, for "Adapt"; clamped so a card never gets silly. */
  let natural = $state<number | null>(null);
  /** The picture's real width / height, for "Keep layout". */
  let rawRatio = $state<number | null>(null);
  function measure(e: Event) {
    const img = e.currentTarget as HTMLImageElement;
    if (!img.naturalWidth || !img.naturalHeight) return;
    rawRatio = img.naturalWidth / img.naturalHeight;
    natural = Math.min(1.6, Math.max(0.55, rawRatio));
  }
  /** "Keep layout": where the centred picture sits in the card, so the title and the highlight
      ring hug the picture rather than the empty card around it. */
  const frameInset = $derived.by(() => {
    if (prefs.artFit !== "frame" || !rawRatio || !cover) return { x: "0%", y: "0%" };
    const box = prefs.homeArtShape === "square" ? 1 : 3 / 4;
    return rawRatio < box
      ? { x: `${((1 - rawRatio / box) / 2) * 100}%`, y: "0%" }
      : { x: "0%", y: `${((1 - box / rawRatio) / 2) * 100}%` };
  });
  const artRatio = $derived(
    prefs.artFit === "adapt" && natural ? `${natural}` : prefs.homeArtShape === "square" ? "1 / 1" : "3 / 4",
  );
  function revealClass(mode: RevealMode) { return mode === "hover" ? "reveal-hover" : mode === "never" ? "reveal-never" : ""; }

  // The cover fills in colour one channel per step, bottom to top: red, green, blue, like liquid
  // rising: each level eases towards its target and its surface is a moving wave.
  // The fill is shared with the options panel (fill.svelte.ts), so both always match.
  $effect(() => {
    if (!stage) return;
    return watchFill(game.id);
  });
  const shown = $derived(fillOf(game.id));

  /**
   * A clip path filled to `v` (0..1) with a wavy top. The waterline travels from one wave height
   * below the card (empty) to one wave height above it (full), so the whole wave stays visible
   * as it rises and only leaves the card at 100%, instead of being cut off by the top edge.
   */
  function liquid(v: number, offset: number) {
    if (v <= 0.001) return "inset(100% 0 0 0)";
    if (v >= 0.999) return "inset(0 0 0 0)";
    const amp = 5;
    const top = (1 - v) * 100;
    const lift = (1 - v) * 2 * amp - amp; // +amp when empty, -amp when full
    const pts: string[] = [];
    for (let i = 0; i <= 16; i++) {
      const x = (i / 16) * 100;
      const y = lift + amp * Math.sin((i / 16) * Math.PI * 3 + fill.phase + offset);
      pts.push(`${x}% calc(${top.toFixed(2)}% + ${y.toFixed(2)}px)`);
    }
    return `polygon(${pts.join(", ")}, 100% 100%, 0% 100%)`;
  }

  const ringColour = ["#ff5a5a", "#3ddc84", "#4d8dff"];
  const R = 26;
  const C = 2 * Math.PI * R;
  /** How far the ring is round: the current step's progress (setup has no %, so its fill). */
  const ring = $derived(stage ? (stage.pct ?? [stage.red, stage.green, stage.blue][stage.step]) : 0);
  /** Every step is full: no ring or counter, the cover just pops into "ready". */
  const stageDone = $derived(!!stage && stage.red >= 1 && stage.green >= 1 && stage.blue >= 0.999);

  // Load covers only when the card scrolls into view.
  // The controller's options button (Triangle, Y, X) opens the info panel.
  onMount(() => {
    const info = () => onInfo(cover);
    el.addEventListener("romora-options", info);
    loadCover();
    return () => {
      el.removeEventListener("romora-options", info);
      coverWatch?.disconnect();
    };
  });

  // Artwork settings or the cache changed: show the cover the current settings pick, live.
  $effect(() => {
    if (art.version === coverVersion) return;
    coverVersion = art.version;
    untrack(() => loadCover(true));
  });

  /**
   * The cached cover at once; otherwise the small one is fetched once the card is near view.
   * `recheck` asks again even with a cached cover, as new settings may prefer another source.
   */
  function loadCover(recheck = false) {
    const request = ++coverRequest;
    coverWatch?.disconnect();
    cover = coverSrc(game.cover) ?? loadedCovers.get(game.id) ?? null;
    if (!game.has_cover || (cover && !recheck)) return;
    coverWatch = new IntersectionObserver(async ([entry]) => {
      if (!entry.isIntersecting) return;
      coverWatch?.disconnect();
      const path = await api.gameCover(game.id, "small").catch(() => null);
      const src = coverSrc(path);
      if (src) loadedCovers.set(game.id, src);
      if (request === coverRequest) cover = src ?? cover;
    }, { rootMargin: "300px" });
    coverWatch.observe(el);
  }

  function primary() {
    // With options open, a card only picks which game the panel shows.
    if (hideActions || stage?.problem || game.save_only) onOpen(cover);
    else if (lib.pullingSave[game.id] !== undefined) return; // its save is coming, then it starts
    else if (downloading) onToggle();
    else if (!game.downloaded) onDownload();
    else onOpen(cover);
  }

  const cardLabel = $derived(
    game.save_only ? `${game.name}: only its save is here. See the save`
    : stage?.problem ? "See which BIOS is missing" : downloading ? (paused ? "Resume download" : "Pause download") : game.downloaded ? `Play ${game.name} (right click for options)` : `Download ${game.name}`,
  );

  function sizeLabel(bytes: number) {
    if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
    return `${Math.max(1, Math.round(bytes / 1024 ** 2))} MB`;
  }
</script>

<div class:pop={!!lib.justReady[game.id]} class="card reveal-container fit-{prefs.artFit}" class:missing={!game.downloaded} class:home style:--fx={frameInset.x} style:--fy={frameInset.y} bind:this={el}>
  <button
    class="art"
    style:--art-ratio={artRatio}
    data-card
    onclick={primary}
    oncontextmenu={(e) => (e.preventDefault(), onInfo(cover))}
    title={cardLabel}
    aria-label={cardLabel}
  >
    {#snippet picture(cls = "")}
      {#if cover}
        <img class={cls} src={cover} alt="" loading="lazy" onload={measure} />
      {:else}
        <span class="placeholder {cls}">{game.name.slice(0, 1)}</span>
      {/if}
    {/snippet}

    {#if stage}
      <span class="channels" class:done={stage.blue >= 1}>
        <span class="ghost">{@render picture()}</span>
        <span class="ch r" style:clip-path={liquid(shown.r, 0)}>{@render picture()}</span>
        <span class="ch g" style:clip-path={liquid(shown.g, 2.1)}>{@render picture()}</span>
        <span class="ch b" style:clip-path={liquid(shown.b, 4.2)}>{@render picture()}</span>
      </span>
      <!-- With options open, the panel carries the words and numbers; the cover only fills. -->
      {#if !hideActions}
      {#if !stage.problem && !stageDone}
        <span class="ringwrap" out:scale={{ duration: 180, start: 0.6 }}>
          <svg class="ring" viewBox="0 0 64 64" style:--ring={ringColour[stage.step]}>
            <circle cx="32" cy="32" r={R} class="track" />
            <circle cx="32" cy="32" r={R} class="bar" stroke-dasharray={C} stroke-dashoffset={C * (1 - ring)} />
          </svg>
          {#if stage.pct !== null}<span class="pct">{Math.floor(stage.pct * 100)}%</span>{/if}
        </span>
      {/if}
      {#if stage.problem}
        <!-- The ring and the fill show progress; only a problem needs words. -->
        <span class="steps problem"><span class="label">{stage.label}</span></span>
        <span class="fix">What's missing?</span>
      {:else if !stageDone && lib.pullingSave[game.id] === undefined}
        <span class="cancel">{paused ? "Resume" : "Pause"}</span>
      {/if}
      {/if}
    {:else}
      <span class="cover" class:only-red={setupMissing && !!lib.saveIssues[game.id]} class:no-green={setupMissing && !lib.saveIssues[game.id]} class:no-blue={!setupMissing && game.downloaded && !!lib.saveIssues[game.id]}>{@render picture()}</span>
    {/if}

    {#if game.save_only}
      <!-- No ROM in the library: the card is the save, marked in the save step's blue. -->
      <span class="save-only" aria-hidden="true">
        <svg viewBox="0 0 24 24"><path d="M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6" /></svg>Save only
      </span>
    {:else if downloading || hideActions}
      <!-- The fill above shows the progress; with options open, the panel shows it instead. -->
    {:else if !game.downloaded}
      <span class="overlay hover">
        <span class="dl">
          <svg viewBox="0 0 24 24"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
        </span>
        <span class="size">{sizeLabel(game.size)}</span>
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

  {#if prefs.homeActionsMode !== "never"}
  <!-- Mouse shortcuts: a controller opens the info with Y (it has Remove too), so the d-pad
       never stops on these small corner buttons. -->
  <div class="meta" class:always={prefs.homeActionsMode === "always"} class:actions-hidden={hideActions} inert={hideActions}>
    <button class="mini icon" tabindex="-1" onclick={() => onInfo(cover)} title="Game info" aria-label="Game info">
      <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 8h.01" /></svg>
    </button>
    {#if removal(game)}
      {#if confirmDelete}
        <button class="mini danger" title={removalNote(game)} onclick={() => ((confirmDelete = false), onDelete())}>Remove</button>
        <button class="mini" onclick={() => (confirmDelete = false)} aria-label="Keep">✕</button>
      {:else}
        <button class="mini icon delete" tabindex="-1" onclick={() => (confirmDelete = true)} title="Remove from this device" aria-label="Remove from this device">
          <svg viewBox="0 0 24 24"><path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12" /></svg>
        </button>
      {/if}
    {/if}
  </div>
  {/if}
</div>

<style>
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .art {
    position: relative;
    aspect-ratio: var(--art-ratio, 3 / 4);
    width: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--surface);
    transition: transform 0.18s ease-out, box-shadow 0.18s;
  }
  /* The highlight ring is drawn on top of everything on the cover, the info and delete buttons
     included, so they sit inside it. */
  .card::after {
    content: "";
    position: absolute;
    inset: 0;
    z-index: 3;
    border: 2px solid transparent;
    border-radius: var(--radius);
    pointer-events: none;
    transition: border-color 0.15s;
  }
  .art:hover,
  .art:focus-visible {
    outline: none;
    box-shadow: 0 10px 28px color-mix(in srgb, var(--media-black) 55%, transparent);
  }
  .card:has(.art:hover)::after,
  .card:has(.art:focus-visible)::after { border-color: var(--accent); }
  /* The whole card lifts, so the info and delete buttons stay attached to the cover's corner. */
  .card { transition: transform 0.18s ease-out; }
  .card:has(.art:hover),
  .card:has(.art:focus-visible),
  .card:has(.meta:hover) {
    transform: scale(1.04);
    z-index: 1;
  }
  @media (prefers-reduced-motion: reduce) {
    .card:has(.art:hover), .card:has(.art:focus-visible), .card:has(.meta:hover) { transform: none; }
  }
  .cover { position: absolute; inset: 0; overflow: hidden; }
  /* Just became ready to play: a quick pop with a flash of the accent ring. */
  .card.pop { animation: pop 0.55s cubic-bezier(0.3, 1.6, 0.5, 1); z-index: 1; }
  .card.pop .art { animation: glow 0.9s ease-out; }
  @keyframes pop { 0% { transform: scale(0.94); } 45% { transform: scale(1.07); } 100% { transform: scale(1); } }
  @keyframes glow { 0% { box-shadow: 0 0 0 0 color-mix(in srgb, var(--accent) 70%, transparent); } 100% { box-shadow: 0 0 0 14px transparent; } }
  @media (prefers-reduced-motion: reduce) { .card.pop, .card.pop .art { animation: none; } }
  /* "Keep layout": the whole art inside the usual card, with bars where it doesn't reach. */
  /* "Keep layout": the whole art, centred in the usual card with no bars behind it, and the
     picture itself keeps the rounded corners. */
  .fit-frame .art { background: transparent; }
  .fit-frame .art:hover, .fit-frame .art:focus-visible { box-shadow: none; }
  .fit-frame .cover, .fit-frame .channels > span { display: flex; align-items: center; justify-content: center; }
  .fit-frame .channels, .fit-frame .cover.only-red, .fit-frame .cover.no-blue, .fit-frame .cover.no-green { background: transparent; }
  .fit-frame .art :global(img) { width: auto; height: auto; max-width: 100%; max-height: 100%; object-fit: contain; border-radius: var(--radius); }
  .fit-frame .cover-details { left: var(--fx); right: var(--fx); bottom: var(--fy); border-radius: 0 0 var(--radius) var(--radius); }
  .card.fit-frame::after { inset: var(--fy) var(--fx); }
  .fit-frame .meta { top: var(--fy); left: var(--fx); }
  .fit-frame .placeholder { width: 100%; border-radius: var(--radius); background: var(--surface); }
  .cover.only-red { filter: url(#romora-only-r); background: var(--media-black); }
  .cover.no-blue { filter: url(#romora-no-b); background: var(--media-black); }
  .cover.no-green { filter: url(#romora-no-g); background: var(--media-black); }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: filter 0.25s, opacity 0.25s;
  }
  .missing img,
  .missing .placeholder {
    filter: grayscale(1);
    opacity: 0.4;
  }
  .placeholder {
    display: grid;
    place-items: center;
    height: 100%;
    font-size: 2.6rem;
    font-weight: 700;
    color: var(--muted);
  }
  .overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    background: color-mix(in srgb, var(--scrim-ink) 45%, transparent);
  }
  .save-only {
    position: absolute;
    top: 8px;
    left: 8px;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 9px 4px 7px;
    border-radius: 999px;
    background: var(--step-setup);
    color: var(--media-white);
    font-size: var(--font-xs);
    font-weight: 700;
    letter-spacing: 0.02em;
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.35);
  }
  .save-only svg {
    width: 13px;
    height: 13px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linejoin: round;
  }
  .overlay.hover {
    opacity: 0;
    transition: opacity 0.15s;
  }
  .art:hover .overlay.hover,
  .art:focus-visible .overlay.hover {
    opacity: 1;
  }
  /* Install fill: three copies of the cover, each keeping one colour channel, added together
     (screen on black) so the finished picture is the original. */
  .channels {
    position: absolute;
    inset: 0;
    background: var(--media-black);
    isolation: isolate;
  }
  .channels > span {
    position: absolute;
    inset: 0;
  }
  .channels :global(img),
  .channels :global(.placeholder) {
    filter: none;
    opacity: 1;
  }
  .ghost {
    filter: grayscale(1) brightness(0.55);
    opacity: 0.35;
    transition: opacity 0.5s;
  }
  .done .ghost {
    opacity: 0;
  }
  .ch {
    mix-blend-mode: screen;
  }
  .ringwrap {
    position: absolute;
    inset: 0 0 34px 0;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
  .ring {
    grid-area: 1 / 1;
    width: 64px;
    height: 64px;
    transform: rotate(-90deg);
    filter: drop-shadow(0 2px 8px color-mix(in srgb, var(--media-black) 50%, transparent));
  }
  .ring circle {
    fill: none;
    stroke-width: 5;
  }
  .track {
    stroke: color-mix(in srgb, var(--scrim-ink) 55%, transparent);
  }
  .bar {
    stroke: var(--ring);
    stroke-linecap: round;
    transition: stroke-dashoffset 0.25s linear, stroke 0.4s;
  }
  .pct {
    grid-area: 1 / 1;
    font-weight: 700;
    font-size: var(--font-small);
    color: var(--media-white);
    text-shadow: 0 1px 6px var(--media-black);
  }
  .ch.r { filter: url(#romora-only-r); }
  .ch.g { filter: url(#romora-only-g); }
  .ch.b { filter: url(#romora-only-b); }
  .channels .placeholder {
    background: linear-gradient(150deg, #8a5cf6, #22c3a6);
    color: var(--media-white);
  }
  .steps {
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 8px;
    display: flex;
    align-items: center;
    padding: 6px 10px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--scrim-ink) 72%, transparent);
    backdrop-filter: blur(8px);
    color: #eceef2;
    font-size: var(--font-xs);
    font-weight: 600;
    min-width: 0;
  }
  .steps.problem {
    background: color-mix(in srgb, var(--danger) 82%, var(--media-black));
  }
  .fix {
    position: absolute;
    top: 8px;
    right: 8px;
    padding: 4px 9px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--scrim-ink) 72%, transparent);
    color: #eceef2;
    font-size: var(--font-xs);
    font-weight: 600;
  }
  /* Same pill as the other labels on a cover, in the Store's "Port" ribbon lettering. */
  .console-line { display: flex; align-items: center; gap: 6px; min-width: 0; max-height: 1.6em; transition: max-height 0.18s ease-out, margin-top 0.18s ease-out; }
  /* Only shown on hover: it takes no room until then, so the title sits on the bottom edge
     and slides up when the console and tag appear. */
  .console-line { margin-top: 3px; }
  .console-line.collapse { max-height: 0; margin-top: 0; }
  .reveal-container:hover .console-line.collapse,
  .reveal-container:focus-within .console-line.collapse { max-height: 1.6em; margin-top: 3px; }
  @media (hover: none) {
    .reveal-container:active .console-line.collapse { max-height: 1.6em; }
  }
  .tag {
    flex: none;
    margin-left: auto;
    margin-right: -10px;
    padding: 3px 10px 3px 7px;
    border-radius: var(--radius-xs) 0 0 var(--radius-xs);
    background: color-mix(in srgb, var(--scrim-ink) 72%, transparent);
    backdrop-filter: blur(8px);
    color: #eceef2;
    font-size: var(--font-2xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    pointer-events: none;
  }
  .tag.port {
    color: var(--accent);
  }
  .label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-variant-numeric: tabular-nums;
  }
  .cancel {
    position: absolute;
    top: 8px;
    right: 10px;
    text-shadow: 0 1px 4px var(--media-black);
    font-size: var(--font-caption);
    color: var(--muted);
    opacity: 0;
    transition: opacity 0.15s;
  }
  .art:hover .cancel {
    opacity: 1;
  }
  .dl {
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: var(--accent);
    display: grid;
    place-items: center;
  }
  .dl svg {
    width: 24px;
    height: 24px;
    fill: none;
    stroke: var(--accent-ink);
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .size {
    font-size: var(--font-caption);
    font-weight: 600;
  }
  .meta {
    position: absolute;
    /* Flush with the card's outer corner, over the hover border. */
    top: 0;
    left: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 0;
    border-radius: var(--radius) 0 8px 0;
    overflow: hidden;
    opacity: 0;
    transition: opacity 0.15s;
  }
  /* "On hover": a pointer over the card, or keyboard/controller focus on it. A mouse click
     leaves no visible focus, so the buttons don't linger after it. */
  .card:hover .meta,
  .card:has(:focus-visible) .meta,
  .meta.always { opacity: 1; }
  .card .meta.actions-hidden { opacity: 0; pointer-events: none; }
  .cover-details {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    display: flex;
    flex-direction: column;
    gap: 0;
    padding: 16px 10px 9px;
    border-radius: 0;
    background: linear-gradient(to bottom, color-mix(in srgb, var(--scrim) 0%, transparent), color-mix(in srgb, var(--scrim) 70%, transparent) 14px, color-mix(in srgb, var(--scrim) 90%, transparent) 100%);
    color: var(--media-white);
    text-align: left;
    pointer-events: none;
  }
  .name {
    font-weight: 600;
    line-height: 1.25;
    /* Real titles run long ("The Legend of Zelda: ..."): two lines, then an ellipsis. */
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .platform {
    font-size: var(--font-caption);
    line-height: 1.25;
    color: #d3d7df;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mini {
    border: 1px solid color-mix(in srgb, var(--media-white) 22%, transparent);
    background: color-mix(in srgb, var(--scrim) 82%, transparent);
    backdrop-filter: blur(6px);
    color: var(--media-white);
    border-radius: var(--radius-sm);
    padding: 7px 9px;
    font-size: var(--font-caption);
    font-weight: 600;
    box-shadow: 0 2px 8px color-mix(in srgb, var(--media-black) 30%, transparent);
  }
  .mini.icon { padding: 7px; }
  /* One dark backing for the whole strip, so no cover peeks through between the buttons. */
  .meta { background: rgb(14, 16, 21); }
  .meta .mini { border-radius: 0; border: 0; box-shadow: none; backdrop-filter: none; }
  .meta .mini:not(.delete):not(.danger):not(:hover) { background: transparent; }
  .meta .mini + .mini { margin-left: -1px; }
  .mini.delete { color: #ff7b86; background: rgba(72, 12, 24, 0.9); border-color: rgba(255, 123, 134, 0.5); }
  .mini:hover { background: rgba(36, 40, 50, 0.95); }
  .mini.delete:hover { color: var(--media-white); background: #bf354b; }
  .mini:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .mini.icon svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    display: block;
  }
  /* The armed "Remove": red and white, also on hover (the strip's rules above must not hide it). */
  .mini.danger,
  .mini.danger:hover {
    background: var(--danger);
    color: var(--media-white);
  }
</style>
