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
  const canRemove = $derived(game.downloaded && game.deletable && !downloading);
  let confirmRemove = $state(false);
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
        <!-- One big button for the game itself: Play or Download. Installing a missing way to play
             lives in the status row below, next to the step it fixes. -->
        {#if game.downloaded && !downloading && !stage && !missingWay}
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
        { key: "game", label: "Game", ok: installing ? lv.r >= 0.999 : game.downloaded, level: lv.r, colour: "#ff5a5a", attention: false },
        { key: "way", label: toInstall?.name ?? "Emulator or port", ok: installing ? lv.g >= 0.999 : !missingWay, level: lv.g, colour: "#3ddc84", attention: !!stage?.problem },
        { key: "save", label: !installing && !saveIssue ? "Save synced" : "Save", ok: installing ? lv.b >= 0.999 : !saveIssue, level: lv.b, colour: "#4d8dff", attention: !installing && !!saveIssue },
      ]}
      <!-- The same three steps, and the same fill, as the cover: game, way to play, save. A step
           fills in its colour and stays filled when done, so nothing jumps at the end. -->
      <!-- Grey means not there yet, its own colour means done or filling, "!" means it needs you.
           Red stays the game's colour only. -->
      <div class="status-row" role="group" aria-label="Ready to play">
        {#each steps as st (st.key)}
          <span
            class="chip"
            class:ok={st.ok}
            class:todo={!st.ok && (installing ? st.level <= 0.001 : true)}
            class:attention={st.attention}
            style:--level={`${Math.round((installing ? st.level : st.ok ? 1 : 0) * 100)}%`}
            style:--c={st.colour}
            title={st.key === "save" && saveIssue && !installing ? saveIssue : st.label}
          >
            {#if st.key === "game"}
              <svg class="kind" viewBox="0 0 24 24" aria-hidden="true"><path d="M7 3h10v18H7zM10 7h4M10 17h4" /></svg>
            {:else if st.key === "way"}
              <svg class="kind" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9h12a3 3 0 0 1 3 3v2a3 3 0 0 1-5.2 2H8.2A3 3 0 0 1 3 14v-2a3 3 0 0 1 3-3zM7 12v2M6 13h2M16 12.5h.01M18 14h.01" /></svg>
            {:else}
              <svg class="kind" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6" /></svg>
            {/if}
            <span class="label">{st.label}</span>
            <svg class="state" viewBox="0 0 24 24" aria-hidden="true">
              {#if st.attention}<path d="M12 5v9M12 19v.01" />{:else if st.ok}<path d="m5 12 5 5 9-10" />{/if}
            </svg>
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
              <button class="btn primary" data-primary onclick={() => installWay(toInstall)} title={`Install ${toInstall.name}`}>Install<span class="long">{toInstall.name}</span></button>
            {/if}
            {#if saveIssue}
              <button class="btn" onclick={() => syncSave(game.id)}>Sync<span class="long">save</span></button>
              <button class="btn ghost long" onclick={() => (lib.savesGameToSync = game.id)}>Open saves</button>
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
          <!-- Playing writes a save, so one line covers both; the save only shows when never played here. -->
          {#if details.last_played || !details.latest_save}
            <div><dt>Last played</dt><dd>{when(details.last_played)}</dd></div>
          {:else}
            <div><dt>Latest save</dt><dd>{when(details.latest_save)}</dd></div>
          {/if}
          <div><dt>{game.downloaded ? "Size on device" : "Download size"}</dt><dd>{size(game.size)}</dd></div>
        </dl>
      {/if}
      {#if canRemove}
        <!-- Removing frees space only; saves stay. It always asks first. -->
        <div class="remove-row" class:asking={confirmRemove}>
          {#if confirmRemove}
            <span class="small">Remove {game.name} from this device? Your saves stay.</span>
            <div class="remove-actions">
              <button class="btn mini-btn" onclick={() => (confirmRemove = false)}>Keep</button>
              <button class="btn mini-btn remove-device" onclick={() => ((confirmRemove = false), onDelete())}>Remove</button>
            </div>
          {:else}
            <button class="btn ghost mini-btn remove-ask" onclick={() => (confirmRemove = true)}>
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" /></svg>
              Remove from device
            </button>
          {/if}
        </div>
      {/if}
      <GameAchievements gameId={game.id} compact />
    </aside>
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
    --pad-top: 28px;
    --pad-x: 28px;
    padding: var(--pad-top) var(--pad-x) 28px;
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
      --pad-top: 16px;
      --pad-x: 20px;
      padding: 16px 20px 24px;
      gap: 14px;
      border-left: 0;
      border-top: 1px solid var(--line);
      box-shadow: 0 -16px 48px rgba(0,0,0,.22);
      animation: focus-up 0.32s cubic-bezier(.22,.75,.2,1);
    }
  }
  @media (max-width: 600px) {
    .panel.home-focus { margin: 0 -14px; --pad-top: 14px; --pad-x: 14px; padding: 14px 14px 20px; }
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
  .status-row .chip {
    display: inline-flex; align-items: center; gap: 6px; padding: 5px 10px; border-radius: 999px;
    font-size: 0.82rem; font-weight: 600; color: var(--text); white-space: nowrap; min-width: 0;
    /* Fills left to right in its colour, in step with the cover, and stays filled when done. */
    background: linear-gradient(to right, color-mix(in srgb, var(--c) 30%, transparent) var(--level), rgba(0,0,0,.25) var(--level));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--c) 45%, transparent);
  }
  /* Not there yet: an empty grey slot, dashed, waiting to fill. */
  .status-row .chip.todo { color: var(--muted); background: transparent; box-shadow: none; outline: 1px dashed color-mix(in srgb, var(--muted) 55%, transparent); outline-offset: -1px; }
  .status-row .chip.todo .kind { color: var(--muted); }
  /* Needs you (missing BIOS, save conflict): the step's own colour, with a "!" that pulses once. */
  .status-row .chip.attention .state { color: var(--c); animation: nudge 0.6s ease-out 2; }
  @keyframes nudge { 50% { transform: scale(1.4); } }
  .status-row .chip .label { overflow: hidden; text-overflow: ellipsis; }
  .status-row svg { flex: none; width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .status-row .kind { color: var(--c); }
  .status-row .state { width: 13px; height: 13px; stroke-width: 2.6; transition: opacity 0.3s; }
  .status-row .state:empty { display: none; }
  .status-row .fixes .btn { gap: 0.3em; padding: 7px 14px; font-size: 0.85rem; }
  .status-row .fixes { display: flex; flex-wrap: nowrap; align-items: center; gap: 8px; margin-left: auto; }
  .status-row .doing { font-size: 0.85rem; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .status-row .doing .pct { margin-left: 6px; color: var(--muted); font-variant-numeric: tabular-nums; }
  /* Narrow: one line. Each step is just its icon; the next step's button sits on the right. */
  @container (max-width: 560px) {
    .status-row { flex-wrap: nowrap; gap: 6px; padding: 8px; }
    .status-row .chip { padding: 6px 8px; gap: 4px; }
    .status-row .chip .label, .status-row .long { display: none; }
    .status-row .fixes { min-width: 0; gap: 6px; }
    .status-row .fixes .btn { padding: 7px 12px; white-space: nowrap; }
  }
  .about { display: flex; flex-direction: column; gap: 10px; }
  .about .section-title, .game-activity .section-title { margin: 0; }
  .remove-row { display: flex; align-items: center; justify-content: flex-end; flex-wrap: wrap; gap: 8px 12px; }
  .remove-row.asking { justify-content: space-between; padding: 10px 12px; border-radius: 12px; background: color-mix(in srgb, var(--danger) 12%, var(--surface-2)); }
  .remove-actions { display: flex; gap: 8px; margin-left: auto; }
  .mini-btn { padding: 6px 12px; font-size: 0.85rem; }
  .remove-ask { gap: 6px; color: var(--muted); }
  .remove-ask:hover { color: var(--danger); }
  .remove-ask svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .remove-device { background: var(--danger); color: #fff; border-color: var(--danger); }
  .remove-device:hover { filter: brightness(1.12); }
  /* One compact card: a line per figure. */
  .game-activity .stats { display: flex; flex-direction: column; gap: 0; margin: 0; padding: 2px 12px; border-radius: 12px; background: var(--surface-2); }
  .game-activity .stats div { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; padding: 8px 0; background: none; border-radius: 0; }
  .game-activity .stats div + div { border-top: 1px solid var(--line); }
  .game-activity dt { font-size: 0.8rem; }
  .game-activity dd { margin: 0; font-size: 0.9rem; }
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
  /* Title, back, play, details and the game/way/save row stay put; the rest scrolls under them. */
  .body {
    grid-area: body;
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
    border-radius: 0;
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
