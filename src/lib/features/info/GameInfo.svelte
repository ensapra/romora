<script lang="ts" module>
  import type { Details as Known } from "$lib/api/api";
  /** Details already fetched this session, so reopening a panel is instant. */
  const detailsSeen = new Map<string, Known>();
</script>

<script lang="ts">
  import Loading from "$lib/ui/Loading.svelte";
  import { onMount, untrack } from "svelte";
  import { api, type Details, type Game, type PlayOption } from "$lib/api/api";
  import { art, coverSrc } from "$lib/state/artwork.svelte";
  import { settleSaves } from "$lib/state/gameSaves.svelte";
  import { installStage, prepareGame } from "$lib/state/installs.svelte";
  import { removal, removalNote } from "$lib/state/removal.svelte";
  import { lib, loadSetups } from "$lib/state/state.svelte";
  import { desktopShortcuts, makeShortcuts, shortcutsAvailable } from "$lib/state/shortcuts.svelte";
  import { fillOf, watchFill } from "$lib/state/fill.svelte";
  import { openPanel } from "$lib/state/gamepad.svelte";
  import HintBar from "$lib/ui/HintBar.svelte";
  import WaysToPlay from "./WaysToPlay.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import GameSaves from "./GameSaves.svelte";
  import { withFiles } from "$lib/state/catalog.svelte";
  import { recommendForSave } from "$lib/utils/playOptions";
  import GameAchievements from "./GameAchievements.svelte";
  import RemoveFromDevice from "$lib/components/RemoveFromDevice.svelte";
  import InfoPane from "./InfoPane.svelte";
  import { bannerUrls, snapUrls } from "$lib/state/coverUrls.svelte";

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
  const canRemove = $derived(!!removal(game) && !downloading);
  let shownCover = $state<string | null>(null);
  let choice = $state<string | null>(null);
  let setupBusy = $state(false);
  let setupAvailable = $state(false);
  /** Ports: hand the port the game so it starts straight in, past its own launcher. */
  let skipToGame = $state(false);
  async function toggleSkipToGame() {
    const next = !skipToGame;
    skipToGame = next;
    try {
      await api.setGameSkipToGame(game.id, next);
    } catch (e) {
      skipToGame = !next;
      error = String(e);
    }
  }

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
    api.gameSkipToGame(game.id).then((s) => (skipToGame = s)).catch(() => {});
    api.playOptions(game.platform, game.name, game.id).then((o) => withFiles(o, (id) => lib.apps.some((a) => a.id === id))).then(async (o) => (options = recommendForSave(o, await api.saveCompat(game.id, o.map((x) => x.id)).catch(() => null)))).catch(() => {});
    api.nativeSetupAvailable(game.id).then((available) => (setupAvailable = available)).catch(() => {});
    return openPanel({
      first: ["[data-primary]", ".info-pane .body button"],
      // Home manages focus as the selected game's card moves into and out of the rail.
      // Restoring the original trigger here can steal focus from a newly selected card.
      restore: !homeFocus,
      onAction: (a) => {
        if (a === "back" || a === "options") {
          onClose();
          return true;
        }
      },
    });
  });

  /** Its source's screenshots (RomM's), those on the server fetched for the session. */
  let serverShots = $state<string[][]>([]);
  let shotsFor = "";
  $effect(() => {
    const list = details?.screenshots ?? [];
    const key = list.join("\n");
    if (key === shotsFor) return;
    shotsFor = key;
    untrack(() => {
      Promise.all(list.map((p) => (/^https:\/\//.test(p) ? Promise.resolve(p) : api.gamePicture(game.id, p).catch(() => null)))).then((urls) => {
        if (shotsFor === key) serverShots = urls.filter((u): u is string => !!u).map((u) => [u]);
      });
    });
  });
  /** The slideshow: its source's screenshots, then an in-game picture and the title screen from the covers Addons. */
  const pictures = $derived([...serverShots, snapUrls(game.platform, game.name), bannerUrls(game.platform, game.name)]);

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

{#snippet stepChips()}
  {@const saveIssue = lib.saveIssues[game.id]}
  {@const installing = downloading || !!stage}
  {@const lv = fillOf(game.id)}
  {@const steps = [
        { key: "game", label: "Game", ok: installing ? lv.r >= 0.999 : game.downloaded, level: lv.r, colour: "#ff5a5a", attention: false },
        { key: "way", label: toInstall?.name ?? "Emulator or port", ok: installing ? lv.g >= 0.999 : !missingWay, level: lv.g, colour: "#3ddc84", attention: !!stage?.problem },
        { key: "save", label: !installing && !saveIssue ? "Save synced" : "Save", ok: installing ? lv.b >= 0.999 : !saveIssue, level: lv.b, colour: "#4d8dff", attention: !installing && !!saveIssue },
      ]}
  <!-- Game, way to play, save: same steps and fill as the cover. Grey: not there yet; own colour: done or filling; "!": needs you. -->
  <div class="status-row steps" role="group" aria-label="Ready to play">
        {#each steps as st (st.key)}
          <!-- A step that needs you is the button that fixes it (sync the save, see what's missing). -->
          <svelte:element
            this={st.attention ? "button" : "span"}
            role={st.attention ? undefined : "img"}
            aria-label={st.attention ? (st.key === "save" ? "Sync save" : "What's missing?") : st.label}
            onclick={st.attention ? () => (st.key === "save" ? settleSaves(game.id, game.name, null, "after_play") : lib.installs[game.id]?.problem && (lib.biosHelp = { gameId: game.id, game: game.name, missing: lib.installs[game.id].problem! })) : undefined}
            class="chip"
            class:ok={st.ok}
            class:todo={!st.ok && (installing ? st.level <= 0.001 : true)}
            class:attention={st.attention}
            style:--level={`${Math.round((installing ? st.level : st.ok ? 1 : 0) * 100)}%`}
            style:--c={st.colour}
            title={st.key === "save" && saveIssue && !installing ? `${saveIssue}: click to sync` : st.attention ? `${st.label}: click to see what's missing` : st.label}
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
          </svelte:element>
        {/each}
  </div>
{/snippet}

<InfoPane title={game.name} backLabel="Back to games" {onClose} rail={homeFocus} id={game.id} asideTitle="Activity" {pictures} wallpapers={[...bannerUrls(game.platform, game.name), ...(shownCover ? [shownCover] : [])]}>
  {#snippet actions()}
        <!-- One big button, always top right: what the game needs next. Play; Download the game;
             install a changed way to play; or, while it installs, its progress and Cancel. -->
        {#if downloading || stage}
          <span class="doing" role="status">{stage?.label ?? "Downloading"}{#if stage?.pct != null} {Math.floor(stage.pct * 100)}%{/if}</span>
          {#if downloading}
            <button class="btn play-icon" data-primary onclick={onCancelDownload} aria-label="Cancel download" title="Cancel download">
              <svg viewBox="0 0 24 24" aria-hidden="true" class="stroke"><path d="m6 6 12 12M18 6 6 18" /></svg>
            </button>
          {/if}
        {:else if game.downloaded && missingWay && toInstall}
          <button class="btn primary play-icon" data-primary onclick={() => installWay(toInstall)} aria-label={`Install ${toInstall.name}`} title={`Install ${toInstall.name}`}>
            <svg viewBox="0 0 24 24" aria-hidden="true" class="stroke"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
          </button>
        {:else if game.downloaded}
          <button class="btn primary play-icon" data-primary disabled={busy} onclick={onPlay} aria-label={thisOne ? (lib.playing?.stage === "running" ? "Playing" : "Starting…") : "Play"} title="Play">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m8 4 13 8-13 8z" /></svg>
          </button>
        {:else if !game.save_only}
          <button class="btn primary play-icon" data-primary onclick={onDownload} aria-label="Download" title="Download the game and what it needs to play">
            <svg viewBox="0 0 24 24" aria-hidden="true" class="stroke"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
          </button>
        {/if}
  {/snippet}
  {#snippet meta()}{game.platform_name}{details?.release_year ? ` · ${details.release_year}` : ""}{/snippet}
  {#snippet primary()}
  {#if game.save_only}
    <!-- Only the save is known: RomM (or the saves folder) has it, the library has no ROM for it. -->
    <p class="save-only-note">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6" /></svg>
      <span><strong>Only your save is here.</strong> <span class="muted">This game isn't in your library, so it can't be played or downloaded. Add it to your library to play it again; this save will be waiting.</span></span>
    </p>
  {:else}
  <div class="ways">
    <WaysToPlay {game} {choice} onChoose={(id) => api.setGameChoice(game.id, id).then(async () => { choice = id; loadSetups(); setupAvailable = await api.nativeSetupAvailable(game.id); }).catch((e) => (error = String(e)))} />
  </div>
  {#if toInstall?.kind === "port"}
    <!-- Off by default: a port's own launcher can hold settings the player needs. -->
    <Toggle checked={skipToGame} onclick={toggleSkipToGame}>
      <span>Skip to game<span class="muted sub">Start {toInstall.name} straight in, past its own launcher</span></span>
    </Toggle>
  {/if}
  {/if}
  <GameSaves {game} />

  {#if game.downloaded && !downloading && setupAvailable}
    <div class="actions">
      <button class="btn" disabled={setupBusy || busy} onclick={reopenPortSetup}>{setupBusy ? "Setting up…" : "Port setup"}</button>
    </div>
  {/if}
    <section class="pane-section" aria-label="About">
      <h3 class="section-title">About<span class="section-tags">
    <div class="pane-tags">{#each details?.genres?.slice(0, 3) ?? [] as genre}<span class="pane-tag">{genre}</span>{/each}</div>
    {#if details?.rating != null}<span class="pane-tag accent">★ {details.rating.toFixed(1)}</span>{/if}
      </span></h3>
      {#if error}
        <p class="error">{error}</p>
      {:else if !details}
        <Loading />
      {:else}
        {#if details.summary}
          <p class="pane-summary" class:clamped={!expanded}>{details.summary}</p>
          {#if details.summary.length > 260}
            <button class="pane-more" onclick={() => (expanded = !expanded)}>{expanded ? "Less" : "More"}</button>
          {/if}
        {:else}
          <p class="muted">No description on RomM.</p>
        {/if}

      {/if}
    </section>
  {/snippet}
  {#snippet asideHead()}{#if game.downloaded || downloading || stage}{@render stepChips()}{/if}{/snippet}
  {#snippet aside()}
      {#if details}
        <dl class="pane-card">
          <div><dt>Play time</dt><dd>{played(details.minutes_played)}</dd></div>
          <!-- Playing writes a save, so one line covers both; the save only shows when never played here. -->
          {#if details.last_played || !details.latest_save}
            <div><dt>Last played</dt><dd>{when(details.last_played)}</dd></div>
          {:else}
            <div><dt>Latest save</dt><dd>{when(details.latest_save)}</dd></div>
          {/if}
          {#if !game.save_only}<div><dt>{game.downloaded ? "Size on device" : "Download size"}</dt><dd>{size(game.size)}</dd></div>{/if}
        </dl>
      {/if}
      <!-- Where the game's files are, in the file manager. -->
      <div class="folders">
        {#if game.downloaded}
          <button class="btn ghost compact-btn" onclick={() => api.openGameFolder(game.id, "rom").catch((e) => (error = String(e)))}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /></svg>
            Game folder
          </button>
        {/if}
        <button class="btn ghost compact-btn" onclick={() => api.openGameFolder(game.id, "saves").catch((e) => (error = String(e)))}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6" /></svg>
          Saves folder
        </button>
        {#if game.downloaded && shortcutsAvailable()}
          <!-- It starts the game through Romora, so saves still sync. Desktops get it on the
               Desktop; Android in the Shortcuts folder, by console, for other front ends. -->
          <button
            class="btn ghost compact-btn"
            title={desktopShortcuts() ? "Put a shortcut to this game on the Desktop" : "Make a shortcut other front ends can start this game with"}
            onclick={async () => (lib.notice = await makeShortcuts([game], desktopShortcuts() ? "desktop" : "folder"))}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5" /></svg>
            Shortcut
          </button>
        {/if}
        {#if canRemove}
          <!-- Removing frees space only; saves stay, and the game's file only goes when allowed. -->
          <RemoveFromDevice name={game.name} note={removalNote(game)} onRemove={onDelete} />
        {/if}
      </div>
      <GameAchievements gameId={game.id} compact />
  {/snippet}
</InfoPane>

<HintBar hints={[{ action: "confirm", label: "Select" }, { action: "back", label: "Close" }]} />

<style>
  .save-only-note {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    margin: 0;
    padding: 12px 14px;
    border-radius: var(--radius-card);
    background: color-mix(in srgb, var(--step-setup) 12%, var(--surface));
    border: 1px solid color-mix(in srgb, var(--step-setup) 35%, transparent);
  }
  .save-only-note svg {
    flex: none;
    width: 20px;
    height: 20px;
    fill: none;
    stroke: var(--step-setup);
    stroke-width: 1.8;
    stroke-linejoin: round;
  }

  .status-row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 10px; padding: 10px 12px; border-radius: var(--radius-card); background: var(--surface-2); }
  .status-row .chip {
    display: inline-flex; align-items: center; gap: 6px; padding: 5px 10px; border-radius: 999px;
    font-size: var(--font-caption); font-weight: 600; color: var(--text); white-space: nowrap; min-width: 0;
    /* Fills left to right in its colour, in step with the cover, and stays filled when done. */
    background: linear-gradient(to right, color-mix(in srgb, var(--c) 30%, transparent) var(--level), color-mix(in srgb, var(--media-black) 25%, transparent) var(--level));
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
  /* Narrow: one line. Each step is just its icon; the next step's button sits on the right. */
  @container (max-width: 560px) {
    .status-row { flex-wrap: nowrap; gap: 6px; padding: 8px; }
    .status-row .chip { padding: 6px 8px; gap: 4px; }
    .status-row .chip .label { display: none; }
  }
  .status-row.steps { padding: 0; background: none; gap: 6px; flex-wrap: nowrap; }
  .status-row.steps .chip { padding: 4px 8px; gap: 4px; }
  .status-row.steps .chip .label { display: none; }
  button.chip { border: 0; font: inherit; cursor: pointer; }
  .doing { margin-left: auto; font-size: var(--font-small); font-weight: 600; color: var(--muted); white-space: nowrap; font-variant-numeric: tabular-nums; }
  .play-icon { margin-left: auto; }
  .doing + .play-icon { margin-left: 0; }
  .folders { display: flex; flex-wrap: wrap; align-items: center; gap: 2px; }
  .folders .compact-btn { gap: 6px; }
  .folders svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .ways { min-width: 0; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; }
</style>
