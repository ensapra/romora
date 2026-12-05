<script lang="ts" module>
  import type { Details as Known } from "./api";
  /** Details already fetched this session, so reopening a panel is instant. */
  const detailsSeen = new Map<string, Known>();
</script>

<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { api, type Details, type Game, type PlayOption } from "./api";
  import { art, coverSrc } from "./artwork.svelte";
  import { installStage, lib, loadSetups, prepareGame, syncSave } from "./state.svelte";
  import { fillOf, watchFill } from "./fill.svelte";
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
  /** Download and setup progress lives here while the panel is open, not on the cover. */
  const stage = $derived(installStage(game.id));
  // Animate the shared fill while installing, the same one the cover shows.
  $effect(() => {
    if (!stage) return;
    return watchFill(game.id);
  });
  /** The ROM is here but nothing to play it with is installed yet. */
  const missingWay = $derived(game.downloaded && !downloading && !stage && !lib.setups[game.id]?.installed);
  let options = $state<PlayOption[]>([]);
  /** The way to play to install: the player's pick, else the recommended one. */
  const toInstall = $derived(options.find((o) => o.id === choice) ?? options.find((o) => o.recommended) ?? options[0] ?? null);
  function installWay(o: PlayOption | null) {
    if (o) void prepareGame(game, o.id, o.name);
  }
  let shownCover = $state<string | null>(null);
  let choice = $state<string | null>(null);
  let setupBusy = $state(false);
  let setupAvailable = $state(false);

  let details = $state<Details | null>(null);
  let error = $state("");
  let expanded = $state(false);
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
    api.playOptions(game.platform, game.name).then((o) => (options = o)).catch(() => {});
    api.nativeSetupAvailable(game.id).then((available) => (setupAvailable = available)).catch(() => {});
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

  function size(bytes: number) {
    if (!bytes) return "—";
    if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
    return `${Math.max(1, Math.round(bytes / 1024 ** 2))} MB`;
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
    <header class="game-heading">
      <div class="title-row">
        <button class="back-arrow" onclick={onClose} aria-label="Back to games" title="Back to games">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m14 6-6 6 6 6M8 12h12" /></svg>
        </button>
        <h2>{game.name}</h2>
        {#if missingWay && toInstall}
          <button class="btn primary play-icon" data-primary onclick={() => installWay(toInstall)} aria-label={`Install ${toInstall.name}`} title={`Install ${toInstall.name} to play`}>
            <svg viewBox="0 0 24 24" aria-hidden="true" class="stroke"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
          </button>
        {:else if game.downloaded && !downloading && !stage}
          <button class="btn primary play-icon" data-primary disabled={busy} onclick={onPlay} aria-label={thisOne ? (lib.playing?.stage === "running" ? "Playing" : "Starting…") : "Play"} title="Play">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m8 4 13 8-13 8z" /></svg>
          </button>
        {:else if !game.downloaded && !downloading}
          <button class="btn primary play-icon" data-primary onclick={onDownload} aria-label="Download" title="Download the game and what it needs to play">
            <svg viewBox="0 0 24 24" aria-hidden="true" class="stroke"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
          </button>
        {/if}
      </div>
      <div class="game-metadata">
        <p class="platform">{game.platform_name}{details?.release_year ? ` · ${details.release_year}` : ""}</p>
        <div class="metadata-badges">
        <div class="tags">
          {#each details?.genres?.slice(0, 3) ?? [] as genre}
            <span class="tag">{genre}</span>
          {/each}
        </div>
        {#if details?.rating != null}<span class="rating">★ {details.rating.toFixed(1)}</span>{/if}
        </div>
      </div>
    </header>

    {#if game.downloaded || downloading || stage}
      {@const saveIssue = lib.saveIssues[game.id]}
      {@const installing = downloading || !!stage}
      {@const lv = fillOf(game.id)}
      {@const steps = [
        { label: "Game", ok: installing ? lv.r >= 0.999 : game.downloaded, level: lv.r, colour: "#ff5a5a" },
        { label: toInstall?.name ?? "Emulator or port", ok: installing ? lv.g >= 0.999 : !missingWay, level: lv.g, colour: "#3ddc84" },
        { label: !installing && !saveIssue ? "Save synced" : "Save", ok: installing ? lv.b >= 0.999 : !saveIssue, level: lv.b, colour: "#4d8dff" },
      ]}
      <!-- The same three steps, and the same fill, as the cover: game, way to play, save. -->
      <div class="status-row" class:bad={!installing && (missingWay || !!saveIssue) || !!stage?.problem} role="group" aria-label="Ready to play">
        {#each steps as st (st.colour)}
          <span
            class="chip"
            class:ok={st.ok}
            class:no={!st.ok && !installing}
            style:--level={`${Math.round((installing ? st.level : 0) * 100)}%`}
            style:--c={st.colour}
            title={!st.ok && !installing && st.colour === "#4d8dff" ? saveIssue : undefined}
          >
            {#if st.ok}<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m5 12 5 5 9-10" /></svg>
            {:else if !installing}<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7l10 10M17 7 7 17" /></svg>{/if}
            {st.label}
          </span>
        {/each}
        <div class="fixes">
          {#if installing}
            <span class="doing" role="status">{stage?.label ?? "Downloading"}{#if stage?.pct != null}<span class="pct"> {Math.floor(stage.pct * 100)}%</span>{/if}</span>
            {#if stage?.problem && lib.installs[game.id]?.problem}
              <button class="btn primary" onclick={() => (lib.biosHelp = { gameId: game.id, game: game.name, missing: lib.installs[game.id].problem! })}>What's missing?</button>
            {/if}
            {#if downloading}<button class="btn" data-primary onclick={onCancelDownload}>Cancel download</button>{/if}
          {:else}
            {#if missingWay && toInstall}
              <button class="btn primary" onclick={() => installWay(toInstall)}>Install {toInstall.name}</button>
            {/if}
            {#if saveIssue}
              <button class="btn" onclick={() => syncSave(game.id)}>Sync save</button>
              <button class="btn ghost" onclick={() => (lib.savesGameToSync = game.id)}>Open saves</button>
            {/if}
          {/if}
        </div>
      </div>
    {/if}


  </div>

  <div class="options-layout">
    <div class="options-primary">
  <div class="ways">
    <WaysToPlay {game} {choice} onChoose={(id) => api.setGameChoice(game.id, id).then(async () => { choice = id; loadSetups(); setupAvailable = await api.nativeSetupAvailable(game.id); }).catch((e) => (error = String(e)))} />
  </div>

  {#if game.downloaded && !downloading && setupAvailable}
    <div class="actions">
      <button class="btn" disabled={setupBusy || busy} onclick={reopenPortSetup}>{setupBusy ? "Setting up…" : "Port setup"}</button>
    </div>
  {/if}
    <section class="about" aria-label="About">
      <h3 class="section-title">About</h3>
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

      {/if}
    </section>
    </div>
    <aside class="game-activity" aria-label="Play history and achievements">
      <h3 class="section-title">Activity</h3>
      {#if details}
        <dl class="stats">
          <div><dt>Play time</dt><dd>{played(details.minutes_played)}</dd></div>
          <div><dt>Last played</dt><dd>{when(details.last_played)}</dd></div>
          <div><dt>Latest save</dt><dd>{when(details.latest_save)}</dd></div>
          <div><dt>{game.downloaded ? "Size on device" : "Download size"}</dt><dd>{size(game.size)}</dd></div>
        </dl>
      {/if}
      <GameAchievements gameId={game.id} compact />
    </aside>
  </div>
  {#if game.downloaded && game.deletable && !downloading}
    <footer class="panel-footer">
      <button class="btn remove-device" onclick={onDelete}>Remove from device</button>
    </footer>
  {/if}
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
    inset: var(--titlebar, 0px) 0 0 max(calc(64px + var(--home-card-width)), calc((100vw - 1320px) / 2 + 64px + var(--home-card-width)));
    margin: 0;
    width: auto;
    height: auto;
    max-height: none;
    display: flex;
    flex-direction: column;
    animation: focus-in 0.38s cubic-bezier(.22,.75,.2,1);
    border: 0;
    border-left: 1px solid var(--line);
    border-radius: 0;
    background: color-mix(in srgb, var(--surface) 80%, transparent);
    backdrop-filter: blur(22px) saturate(1.2);
    box-shadow: -24px 0 80px rgba(0,0,0,.28);
  }
  .back-arrow { position: relative; flex: none; display: grid; place-items: center; width: 34px; height: 34px; padding: 7px; border: 1px solid var(--line); border-radius: 8px; background: var(--surface-2); color: var(--text); }
  .back-arrow svg { width: 20px; height: 20px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
  .back-arrow:hover { color: var(--accent); }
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
  }
  /* Narrow screens (phones, landscape too): the games run in a strip along the top and the
     options fill the rest of the screen below it. */
  @media (max-width: 800px) {
    .panel.home-focus {
      position: relative;
      inset: auto;
      flex: 1;
      min-height: 0;
      overflow-y: auto;
      margin: 0 -28px;
      padding: 16px 20px 24px;
      gap: 14px;
      border-left: 0;
      border-top: 1px solid var(--line);
      box-shadow: 0 -16px 48px rgba(0,0,0,.22);
      animation: focus-up 0.32s cubic-bezier(.22,.75,.2,1);
    }
  }
  @media (max-width: 600px) {
    .panel.home-focus { margin: 0 -14px; padding: 14px 14px 20px; }
  }
  @keyframes focus-up {
    from { opacity: 0; transform: translateY(20px); }
  }
  .panel, .panel.home-focus { display: flex; flex-direction: column; container-type: inline-size; overflow-x: hidden; }
  .options-layout { display: grid; grid-template-columns: minmax(0, 1fr); gap: 24px; }
  .options-primary, .game-activity { display: flex; flex-direction: column; gap: 16px; min-width: 0; align-self: start; }
  .options-primary .actions { align-self: stretch; }
  .play-icon { margin-left: auto; flex: none; width: 42px; height: 42px; padding: 10px; display: grid; place-items: center; }
  .play-icon svg { width: 22px; height: 22px; fill: currentColor; }
  .play-icon svg.stroke { fill: none; stroke: currentColor; stroke-width: 2.4; stroke-linecap: round; stroke-linejoin: round; }
  .status-row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 10px; padding: 10px 12px; border-radius: 12px; background: var(--surface-2); }
  .status-row.bad { background: color-mix(in srgb, var(--danger) 14%, var(--surface-2)); }
  .status-row .chip {
    display: inline-flex; align-items: center; gap: 6px; padding: 5px 10px; border-radius: 999px; font-size: 0.82rem; font-weight: 600; color: var(--muted);
    /* Fills left to right in its colour, in step with the cover. */
    background: linear-gradient(to right, color-mix(in srgb, var(--c) 35%, transparent) var(--level), rgba(0,0,0,.25) var(--level));
  }
  .status-row .doing { font-size: 0.85rem; font-weight: 600; }
  .status-row .doing .pct { margin-left: 6px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .status-row svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 2.4; stroke-linecap: round; stroke-linejoin: round; }
  .status-row .chip.ok { color: var(--accent); }
  .status-row .chip.no { color: #ff7b86; }
  .status-row .fixes { display: flex; flex-wrap: wrap; gap: 8px; margin-left: auto; }
  .about { display: flex; flex-direction: column; gap: 10px; }
  .about .section-title, .game-activity .section-title { margin: 0; }
  .panel-footer { display: flex; justify-content: flex-end; margin-top: auto; padding-top: 12px; }
  .remove-device { background: var(--danger); color: #fff; border-color: var(--danger); }
  .remove-device:hover { filter: brightness(1.12); }
  .game-activity .stats { grid-template-columns: minmax(0, 1fr); margin: 0; }
  .game-activity .stats div { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 10px 12px; }
  .game-activity dd { margin: 0; }
  @container (min-width: 560px) {
    .options-layout { grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr); }
  }
  .art {
    grid-area: art;
    width: min(180px, 100%);
    flex-shrink: 0;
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
  .game-heading { display: flex; flex-direction: column; gap: 12px; }
  .title-row { display: flex; align-items: center; gap: 12px; }
  .title-row h2 { margin: 0; min-width: 0; overflow-wrap: anywhere; }
  .game-metadata { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .game-metadata .platform { flex-shrink: 0; }
  .metadata-badges { margin-left: auto; display: flex; align-items: center; justify-content: flex-end; flex-wrap: wrap; gap: 8px; min-width: 0; }
  .game-metadata .tags { min-width: 0; }
  .game-metadata .rating { flex-shrink: 0; }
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
