<script lang="ts" module>
  import type { Details as Known } from "./api";
  /** Details already fetched this session, so reopening a panel is instant. */
  const detailsSeen = new Map<string, Known>();
</script>

<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { api, pickImageFile, type Details, type Game } from "./api";
  import { art, artworkChanged, coverSrc } from "./artwork.svelte";
  import { lib, loadSetups } from "./state.svelte";
  import { focusFirst, onAction } from "./gamepad.svelte";
  import HintBar from "./HintBar.svelte";
  import WaysToPlay from "./WaysToPlay.svelte";
  import GameAchievements from "./GameAchievements.svelte";

  let {
    game,
    cover,
    downloading,
    onClose,
    onDownload,
    onCancelDownload,
    onPlay,
    onDelete,
    homeFocus = false,
  }: {
    game: Game;
    cover: string | null;
    downloading: boolean;
    onClose: () => void;
    onDownload: () => void;
    onCancelDownload: () => void;
    onPlay: () => void;
    onDelete: () => void;
    homeFocus?: boolean;
  } = $props();

  const busy = $derived(lib.playing !== null);
  const thisOne = $derived(lib.playing?.id === game.id);
  let shownCover = $state<string | null>(null);
  let choice = $state<string | null>(null);
  let setupBusy = $state(false);
  let setupAvailable = $state(false);

  let details = $state<Details | null>(null);
  let error = $state("");
  let expanded = $state(false);
  let artworkOptions = $state<{ source: string; label: string; path: string | null; selected?: boolean }[]>([]);
  let artworkBusy = $state(false);
  let artworkError = $state("");

  async function loadArtworkOptions() {
    artworkOptions = await api.artworkOptions(game.id).catch(() => []);
  }

  async function updateArtwork(run: () => Promise<unknown>) {
    artworkBusy = true;
    artworkError = "";
    try {
      await run();
      await loadArtworkOptions();
      await artworkChanged();
    } catch (e) {
      artworkError = String(e);
    } finally {
      artworkBusy = false;
    }
  }

  /** The panel shows the cover large, so it asks for the large one (RomM has a bigger file). */
  async function loadLargeCover(keepShown = false) {
    const path = await api.gameCover(game.id, "large").catch(() => null);
    shownCover = coverSrc(path) ?? (keepShown ? shownCover : null);
  }

  // Artwork settings, this game's artwork or the cache changed: show the new cover and choices.
  let coverVersion = art.version;
  $effect(() => {
    if (art.version === coverVersion) return;
    coverVersion = art.version;
    untrack(() => {
      void loadLargeCover();
      void loadArtworkOptions();
    });
  });

  onMount(() => {
    shownCover = cover;
    if (game.has_cover) void loadLargeCover(true);
    // Show what was fetched before at once, then refresh it.
    const known = detailsSeen.get(game.id);
    if (known) details = known;
    else api.cachedGameDetails(game.id).then((d) => d && !details && (details = d)).catch(() => {});
    api
      .gameDetails(game.id)
      .then((d) => {
        details = d;
        detailsSeen.set(game.id, d);
      })
      .catch((e) => {
        if (!details) error = String(e);
      });
    api.gameChoice(game.id).then((c) => (choice = c)).catch(() => {});
    api.nativeSetupAvailable(game.id).then((available) => (setupAvailable = available)).catch(() => {});
    loadArtworkOptions();
    const previous = document.activeElement as HTMLElement | null;
    queueMicrotask(() => focusFirst("[data-primary]"));
    const off = onAction((a) => {
      if (a === "back" || a === "options") {
        onClose();
        return true;
      }
    });
    return () => {
      off();
      // Home manages focus as the selected game's card moves into and out of the rail.
      // Restoring the original trigger here can steal focus from a newly selected card.
      if (!homeFocus) previous?.focus({ preventScroll: true });
    };
  });

  function played(minutes: number | null | undefined) {
    if (minutes == null) return "—";
    if (minutes < 60) return minutes === 0 ? "Not yet" : `${minutes} min`;
    return `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
  }

  async function reopenPortSetup() {
    if (!setupAvailable) return;
    setupBusy = true;
    error = "";
    try { await api.nativeSetup(game.id, null); }
    catch (e) { error = String(e); }
    finally { setupBusy = false; }
  }

  // Each change bumps the artwork version, which reloads the cover here and in every view.
  async function chooseArtwork(source: string) {
    await updateArtwork(() => api.chooseArtwork(game.id, source));
  }

  async function addCustomArtwork() {
    const path = await pickImageFile();
    if (path) await updateArtwork(() => api.setCustomArtwork(game.id, path));
  }

  async function clearCustomArtwork() {
    await updateArtwork(() => api.clearCustomArtwork(game.id));
  }

  async function refreshArtwork() {
    await updateArtwork(() => api.refreshArtwork(game.id));
  }

  function when(iso: string | null | undefined) {
    if (!iso) return "—";
    const d = new Date(iso);
    const days = Math.floor((Date.now() - d.getTime()) / 86_400_000);
    if (days <= 0) return "Today";
    if (days === 1) return "Yesterday";
    if (days < 30) return `${days} days ago`;
    return d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
  }
</script>

<div class="scrim" class:home-focus={homeFocus} onclick={onClose} role="presentation"></div>
<div class="panel" class:home-focus={homeFocus} data-game-id={game.id} data-nav-scope={homeFocus ? undefined : ""} role="dialog" aria-label={game.name}>
  <div class="art" class:focus-hidden={homeFocus}>
    {#if shownCover}<img src={shownCover} alt="" />{:else}<span>{game.name.slice(0, 1)}</span>{/if}
  </div>

  <div class="body">
    <p class="platform">{game.platform_name}{details?.release_year ? ` · ${details.release_year}` : ""}</p>
    <h2>{game.name}</h2>

    <section class="artwork-tools" aria-label="Artwork">
      <div class="artwork-heading">
        <strong>Artwork</strong>
        <button class="more" disabled={artworkBusy} onclick={refreshArtwork}>Refresh</button>
      </div>
      <div class="artwork-options">
        {#each artworkOptions as option (option.source)}
          <button class="artwork-option" class:selected={option.selected} disabled={artworkBusy || option.source === "custom"} onclick={() => chooseArtwork(option.source)}>
            {#if option.path}<img src={coverSrc(option.path) ?? undefined} alt="" />{/if}
            <span>{option.label}</span>
            {#if option.selected}<span class="selected-mark">Selected</span>{/if}
          </button>
        {/each}
      </div>
      <div class="artwork-actions">
        <button class="more" disabled={artworkBusy} onclick={addCustomArtwork}>Choose custom cover</button>
        {#if artworkOptions.some((option) => option.source === "custom")}
          <button class="more" disabled={artworkBusy} onclick={clearCustomArtwork}>Clear custom cover</button>
        {/if}
      </div>
      {#if artworkError}<p class="error">{artworkError}</p>{/if}
    </section>

    {#if details?.rating != null || details?.genres?.length}
      <div class="tags">
        {#if details?.rating != null}
          <span class="rating">★ {details.rating.toFixed(1)}</span>
        {/if}
        {#each details?.genres?.slice(0, 3) ?? [] as g}
          <span class="tag">{g}</span>
        {/each}
      </div>
    {/if}

    {#if error}
      <p class="error">{error}</p>
    {:else if !details}
      <div class="loading"><span></span><span></span><span></span></div>
    {:else}
      {#if details.summary}
        <p class="summary" class:clamped={!expanded}>{details.summary}</p>
        {#if details.summary.length > 260}
          <button class="more" onclick={() => (expanded = !expanded)}>{expanded ? "Less" : "More"}</button>
        {/if}
      {:else}
        <p class="muted">No description on RomM.</p>
      {/if}

      <dl class="stats">
        <div><dt>Played</dt><dd>{played(details.minutes_played)}</dd></div>
        <div><dt>Last played</dt><dd>{when(details.last_played)}</dd></div>
        <div><dt>Latest save</dt><dd>{when(details.latest_save)}</dd></div>
      </dl>
    {/if}

    <GameAchievements gameId={game.id} />
  </div>

  <!-- Under the cover on wide screens, so the main choice sits beside the art. -->
  <div class="ways">
    <WaysToPlay {game} {choice} onChoose={(id) => api.setGameChoice(game.id, id).then(async () => { choice = id; loadSetups(); setupAvailable = await api.nativeSetupAvailable(game.id); }).catch((e) => (error = String(e)))} />
  </div>

  <div class="actions">
    {#if downloading}
      <button class="btn" data-primary disabled>Downloading…</button>
      <button class="btn" onclick={onCancelDownload}>Cancel download</button>
    {:else if !game.downloaded}
      <button class="btn primary" data-primary onclick={onDownload}>Download</button>
    {:else}
      <button class="btn primary" data-primary disabled={busy} onclick={onPlay}>
        {thisOne ? (lib.playing?.stage === "running" ? "Playing" : "Starting…") : "Play"}
      </button>
      {#if game.deletable}
        <button class="btn" onclick={onDelete}>Remove from device</button>
      {/if}
      {#if setupAvailable}
        <button class="btn" disabled={setupBusy || busy} onclick={reopenPortSetup}>{setupBusy ? "Setting up…" : "Port setup"}</button>
      {/if}
    {/if}
    <button class="btn ghost" onclick={onClose}>Close</button>
  </div>
</div>

<HintBar hints={[{ action: "confirm", label: "Select" }, { action: "back", label: "Close" }]} />

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgba(6, 7, 10, 0.72);
    backdrop-filter: blur(6px);
    z-index: 10;
    animation: fade 0.15s;
  }
  .panel {
    position: fixed;
    z-index: 11;
    inset: 0;
    margin: auto;
    width: min(860px, calc(100% - 32px));
    height: fit-content;
    max-height: calc(100% - 48px);
    overflow-y: auto;
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    grid-template-rows: auto 1fr auto;
    grid-template-areas:
      "art body"
      "ways body"
      "ways actions";
    gap: 20px 28px;
    padding: 28px;
    background: var(--surface);
    border-radius: 20px;
    animation: rise 0.2s ease-out;
  }
  .scrim.home-focus {
    background: rgba(6, 7, 10, 0.38);
    backdrop-filter: blur(8px);
    animation: fade 0.28s ease;
  }
  .panel.home-focus {
    inset: 94px 28px 28px max(calc(64px + var(--home-card-width)), calc((100vw - 1320px) / 2 + 64px + var(--home-card-width)));
    margin: 0;
    width: auto;
    height: auto;
    max-height: none;
    display: flex;
    flex-direction: column;
    animation: focus-in 0.38s cubic-bezier(.22,.75,.2,1);
    border: 1px solid var(--line);
    box-shadow: 0 24px 80px rgba(0,0,0,.34);
  }
  .art.focus-hidden { display: none; }
  @keyframes focus-in {
    from { opacity: 0; transform: translateX(20px) scale(.985); }
  }
  /* Phones: one column. Info first, then ways to play, with Play at the bottom. */
  @media (max-width: 640px) {
    .panel {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: none;
      grid-template-areas: "art" "body" "ways" "actions";
      gap: 16px;
    }
    .art {
      max-width: 180px;
    }
    .panel.home-focus {
      inset: 12px 10px 12px calc(26px + var(--home-card-width));
      width: auto;
      max-height: calc(100% - 24px);
      height: auto;
      padding: 14px;
      gap: 12px;
      grid-template-columns: minmax(0, 1fr);
      grid-template-areas: "art" "body" "ways" "actions";
    }
  }
  @media (min-width: 641px) and (max-width: 800px) {
    .panel.home-focus {
      inset: 72px 10px 14px calc(40px + var(--home-card-width));
      padding: 16px;
      gap: 12px;
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: none;
      grid-template-areas: "art" "body" "ways" "actions";
    }
    .panel.home-focus .art { max-width: 180px; }
  }
  .art {
    grid-area: art;
    aspect-ratio: 3 / 4;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--surface-2);
    display: grid;
    place-items: center;
    font-size: 3rem;
    font-weight: 700;
    color: var(--muted);
  }
  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .ways {
    grid-area: ways;
    min-width: 0;
  }
  .body {
    grid-area: body;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .artwork-tools {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border-radius: 12px;
    background: var(--surface-2);
  }
  .artwork-heading,
  .artwork-actions {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .artwork-heading { justify-content: space-between; }
  .artwork-options {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .artwork-option {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    max-width: 100%;
    padding: 5px 9px 5px 5px;
    border: 1px solid transparent;
    border-radius: 9px;
    background: var(--surface);
    text-align: left;
  }
  .artwork-option.selected { border-color: var(--accent); }
  .artwork-option img {
    width: 28px;
    height: 36px;
    flex: none;
    border-radius: 4px;
    object-fit: cover;
  }
  .selected-mark { color: var(--accent); font-size: 0.72rem; }
  .artwork-actions { flex-wrap: wrap; }
  .artwork-tools .error { margin: 0; }
  .platform {
    margin: 0;
    color: var(--muted);
    font-size: 0.85rem;
  }
  h2 {
    margin: -6px 0 0;
    font-size: 1.8rem;
    line-height: 1.1;
    letter-spacing: -0.01em;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tag,
  .rating {
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--surface-2);
    font-size: 0.8rem;
    color: var(--muted);
  }
  .rating {
    color: var(--accent);
    font-weight: 600;
  }
  .summary {
    margin: 0;
    line-height: 1.55;
    color: var(--text-2);
  }
  .clamped {
    display: -webkit-box;
    -webkit-line-clamp: 5;
    line-clamp: 5;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .more {
    align-self: flex-start;
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    font-weight: 600;
    font-size: 0.85rem;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
    margin: 6px 0 0;
  }
  .stats div {
    background: var(--surface-2);
    border-radius: 12px;
    padding: 12px 14px;
  }
  dt {
    font-size: 0.75rem;
    color: var(--muted);
  }
  dd {
    margin: 4px 0 0;
    font-weight: 600;
  }
  .actions {
    grid-area: actions;
    align-self: end;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .actions .ghost {
    margin-left: auto;
  }
  .loading {
    display: flex;
    gap: 6px;
    padding: 20px 0;
  }
  .loading span {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
    animation: pulse 1s infinite;
  }
  .loading span:nth-child(2) {
    animation-delay: 0.15s;
  }
  .loading span:nth-child(3) {
    animation-delay: 0.3s;
  }
  @keyframes pulse {
    50% {
      opacity: 0.2;
    }
  }
  @keyframes rise {
    from {
      transform: translateY(12px);
      opacity: 0;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
