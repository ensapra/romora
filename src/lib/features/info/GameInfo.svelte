<script lang="ts" module>
  import type { Details as Known } from "$lib/api/api";
  import Icon from "$lib/ui/Icon.svelte";
  /** Details already fetched this session, so reopening a panel is instant. */
  const detailsSeen = new Map<string, Known>();
</script>

<script lang="ts">
  import Loading from "$lib/ui/Loading.svelte";
  import { onMount, untrack } from "svelte";
  import { api, type Details, type Game, type PlayOption } from "$lib/api/api";
  import { art, coverSrc } from "$lib/state/artwork.svelte";
  import { installStage, prepareGame } from "$lib/state/installs.svelte";
  import { removal, removalNote } from "$lib/state/removal.svelte";
  import { lib, loadSetups } from "$lib/state/state.svelte";
  import { desktopShortcuts, makeShortcuts, shortcutsAvailable } from "$lib/state/shortcuts.svelte";
  import { fillOf, watchFill } from "$lib/state/fill.svelte";
  import WaysToPlay from "./WaysToPlay.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import GameSaves from "./GameSaves.svelte";
  import { withFiles } from "$lib/state/catalog.svelte";
  import { recommendForSave } from "$lib/utils/playOptions";
  import GameAchievements from "./GameAchievements.svelte";
  import RemoveFromDevice from "$lib/components/RemoveFromDevice.svelte";
  import SetupSteps from "./SetupSteps.svelte";
  import InfoPane from "./InfoPane.svelte";
  import Summary from "./Summary.svelte";
  import { bannerUrls, snapUrls } from "$lib/state/coverUrls.svelte";
  import { wallpaperUrls } from "$lib/state/wallpapers.svelte";
  import { formatBytes, timeAgo } from "$lib/utils/format";
  
  let {
    game,
    cover,
    downloading,
    onClose,
    onDownload,
    onCancelDownload,
    onPlay,
    onDelete,
  }: {
    game: Game;
    cover: string | null;
    downloading: boolean;
    onClose: () => void;
    onDownload: () => void;
    onCancelDownload: () => void;
    onPlay: () => void;
    onDelete: () => void;
  } = $props();

  const busy = $derived(lib.playing !== null);
  const thisOne = $derived(lib.playing?.id === game.id);
  /** Download and setup progress lives here while the panel is open, not on the cover. */
  const stage = $derived(installStage(game.id));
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

  /** The same wide pictures as behind Home. */
  const banners = $derived(wallpaperUrls({ console: game.platform, title: game.name, igdb: game.igdb }));

  /** The list follows a game played while this is open; the details may know of play elsewhere. */
  const lastPlayed = $derived(Math.max(details?.last_played ? Date.parse(details.last_played) / 1000 : 0, game.last_played ?? 0));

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

</script>

<InfoPane title={game.name} backLabel="Back to games" {onClose} id={game.id} asideTitle="Files" {pictures} {banners} wallpapers={[...bannerUrls(game.platform, game.name), ...(shownCover ? [shownCover] : [])]}>
  {#snippet actions()}
        <!-- One big button, always at the banner's right: what the game needs next. Play; Download the game;
             install a changed way to play; or, while it installs, its progress and Cancel. Once
             there is nothing left to cancel, Play already waits there, so the place and its focus
             stay (aria-disabled, because a disabled button can't keep focus). -->
        <div class="act">
        {#if game.downloaded || downloading || stage}
        <div class="progress">
        {#if downloading || stage}
          <span class="doing" role="status">{stage?.label ?? "Downloading"}{#if stage?.pct != null}{" "}{Math.floor(stage.pct * 100)}%{/if}</span>
        {/if}
        <SetupSteps {game} wayName={toInstall?.name} {missingWay} />
        </div>
        {/if}
        {#if downloading}
          <button class="btn play-icon" data-primary onclick={onCancelDownload} aria-label="Cancel download" title="Cancel download">
            <Icon name="close" size="20px" weight={2.4} />Cancel
          </button>
        {:else if game.downloaded && missingWay && toInstall}
          <button class="btn primary play-icon" data-primary onclick={() => installWay(toInstall)} aria-label={`Install ${toInstall.name}`} title={`Install ${toInstall.name}`}>
            <Icon name="download" size="20px" weight={2.4} />Install
          </button>
        {:else if game.downloaded || stage}
          <button class="btn primary play-icon" data-primary aria-disabled={busy || !!stage} onclick={() => !busy && !stage && onPlay()} aria-label={stage ? stage.label : thisOne ? (lib.playing?.stage === "running" ? "Playing" : "Starting…") : "Play"} title={stage?.label ?? "Play"}>
            <Icon name="play" size="20px" />Play
          </button>
        {:else if !game.save_only}
          <button class="btn primary play-icon" data-primary onclick={onDownload} aria-label="Download" title="Download the game and what it needs to play">
            <Icon name="download" size="20px" weight={2.4} />Download
          </button>
        {/if}
        </div>
  {/snippet}
  {#snippet meta()}{game.platform_name}{details?.release_year ? ` · ${details.release_year}` : ""}{#if details?.rating != null}{" · "}<span class="rating">★ {details.rating.toFixed(1)}</span>{/if}{/snippet}
  {#snippet facts()}
    {#if details}
      <div><dt>Played</dt><dd>{played(details.minutes_played)}</dd></div>
      <!-- Playing writes a save, so one line covers both; the save only shows when never played here. -->
      {#if lastPlayed || !details.latest_save}
        <div><dt>Last played</dt><dd>{lastPlayed ? timeAgo(lastPlayed) : "—"}</dd></div>
      {:else}
        <div><dt>Latest save</dt><dd>{details.latest_save ? timeAgo(details.latest_save) : "—"}</dd></div>
      {/if}
    {/if}
    {#if !game.save_only && game.size}<div><dt>{game.downloaded ? "Size on device" : "Download size"}</dt><dd>{formatBytes(game.size)}</dd></div>{/if}
  {/snippet}
  {#snippet pair()}
  {#if game.save_only}
    <!-- Only the save is known: RomM (or the saves folder) has it, the library has no ROM for it. -->
    <p class="save-only-note">
      <span class="mark"><Icon name="save" size="20px" weight={1.8} /></span>
      <span><strong>Only your save is here.</strong> <span class="muted">This game isn't in your library, so it can't be played or downloaded. Add it to your library to play it again; this save will be waiting.</span></span>
    </p>
  {:else}
  <div class="ways">
    <WaysToPlay {game} {choice} onChoose={(id) => api.setGameChoice(game.id, id).then(async () => { choice = id; loadSetups(); setupAvailable = await api.nativeSetupAvailable(game.id); }).catch((e) => (error = String(e)))} />
  </div>
  {/if}
  {/snippet}
  {#snippet beside()}
  <GameSaves {game} />
  {#if toInstall?.kind === "port" && !game.save_only}
    <!-- Off by default: a port's own launcher can hold settings the player needs. -->
    <Toggle checked={skipToGame} onclick={toggleSkipToGame}>
      <span>Skip to game<span class="muted sub">Start {toInstall.name} straight in, past its own launcher</span></span>
    </Toggle>
  {/if}
  {/snippet}
  {#snippet primary()}
  {#if game.downloaded && !downloading && setupAvailable}
    <div class="actions">
      <button class="btn" disabled={setupBusy || busy} onclick={reopenPortSetup}>{setupBusy ? "Setting up…" : "Port setup"}</button>
    </div>
  {/if}
    <section class="pane-section" aria-label="About">
      <h3 class="section-title">About</h3>
      {#if error}
        <p class="error">{error}</p>
      {:else if !details}
        <Loading />
      {:else}
        {#if details.summary}
          <Summary text={details.summary} />
        {:else}
          <p class="muted">No description on RomM.</p>
        {/if}

      {/if}
    </section>
  {/snippet}
  {#snippet aside()}
      <!-- Where the game's files are, in the file manager. -->
      <div class="folders">
        {#if game.downloaded}
          <button class="btn ghost compact-btn" onclick={() => api.openGameFolder(game.id, "rom").catch((e) => (error = String(e)))}>
            <Icon name="folder" size="15px" />
            Game folder
          </button>
        {/if}
        <button class="btn ghost compact-btn" onclick={() => api.openGameFolder(game.id, "saves").catch((e) => (error = String(e)))}>
          <Icon name="save" size="15px" />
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
            <Icon name="external" size="15px" />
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
  .save-only-note .mark { color: var(--step-setup); }

  .rating { color: var(--accent); }
  .doing { font-size: var(--font-small); font-weight: 600; color: var(--text); white-space: nowrap; font-variant-numeric: tabular-nums; }
  /* What is ready, or how far it is, over the button. */
  .act { flex: 1; display: flex; flex-direction: column; align-items: stretch; gap: 12px; }
  /* Beside the title: the words sit over the whole heading (InfoPane.svelte), so they never take
     width from the title, which would wrap as an install starts and jump back as it ends. */
  @container (min-width: 521px) {
    .doing { position: absolute; right: 0; bottom: calc(100% + 10px); text-shadow: 0 0 3px var(--bg), 0 1px 12px var(--bg); }
  }
  .progress { display: flex; align-items: center; justify-content: flex-end; gap: 12px; }
  .folders { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 2px; margin-left: -12px; }
  .folders :global(.remove-row) { margin-left: 0; }
  .folders .compact-btn { gap: 6px; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; }
</style>
