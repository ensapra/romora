<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { fly } from "svelte/transition";
  import { romm } from "$lib/state/rommStatus.svelte";
  import { refresh, refreshAll } from "$lib/state/refresh.svelte";
  import { openSettings } from "$lib/state/settingsWindow.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import { api, inApp, onCatalogChanged, type Game, type GameRef, type SetupState, type StoreItem } from "$lib/api/api";
  import { coverSrc } from "$lib/state/artwork.svelte";
  import { registerConsoleNames } from "$lib/utils/consoles";
  import Logo from "$lib/ui/Logo.svelte";
  import TabIcon from "$lib/ui/TabIcon.svelte";
  import GameInfo from "$lib/features/info/GameInfo.svelte";
  import PlayPicker from "$lib/features/play/PlayPicker.svelte";
  import Glyph from "$lib/ui/Glyph.svelte";
  import HintBar from "$lib/ui/HintBar.svelte";
  import Search from "./Search.svelte";
  import type { Result, ResultKind } from "$lib/utils/search";
  import { fadeSwap, focusCard, morphFocus } from "$lib/state/focus.svelte";
  import { focusFirst, focusItem, onAction, pad } from "$lib/state/gamepad.svelte";
  import { loadGithub } from "$lib/state/github.svelte";
  import { platform } from "$lib/platform/platform.svelte";
  import "$lib/state/settingsSync.svelte";
  import { followLaunchRequests } from "$lib/state/shortcuts.svelte";
  import BiosHelp from "./BiosHelp.svelte";
  import SaveConvertDialog from "$lib/features/play/SaveConvertDialog.svelte";
  import SaveQuestionDialog from "$lib/features/play/SaveQuestionDialog.svelte";
  import { activeCount, cancelDownload } from "$lib/state/downloads.svelte";
  import { askDownload, dismissInstall, prepareGame } from "$lib/state/installs.svelte";
  import { listen } from "$lib/state/listen.svelte";
  import { playGame } from "$lib/state/play.svelte";
  import { removeGame } from "$lib/state/removal.svelte";
  import { lib, loadApps, loadGames } from "$lib/state/state.svelte";
  import PlayTab from "$lib/features/play/PlayTab.svelte";
  import LibraryTab from "$lib/features/library/LibraryTab.svelte";
  import StoreTab from "$lib/features/store/StoreTab.svelte";
  import DownloadsTab from "$lib/features/downloads/DownloadsTab.svelte";
  import { appSheet, catalog, catalogItem, closeApp, hideApp, nav, setCatalog, showApp } from "$lib/state/catalog.svelte";
  import AppInfo from "$lib/features/info/AppInfo.svelte";

  let { setup }: { setup: SetupState } = $props();
  const rommLabel = $derived(
    romm.state === "ok" ? "RomM connected" : romm.state === "error" ? "RomM not connected" : "Checking RomM…",
  );

  const tabs = [
    { id: "play", label: "Home" },
    { id: "library", label: "Library" },
    { id: "store", label: "Store" },
    { id: "downloads", label: "Downloads" },
  ] as const;
  type Tab = (typeof tabs)[number]["id"];

  let tab = $state<Tab>("play");
  let dir = $state(1);
  let navEl = $state<HTMLElement>();
  let ind = $state({ x: 0, y: 0, w: 0, h: 0, ready: false });

  /** Slide the indicator under the active tab (the logo tile counts as the Play tab). */
  async function place() {
    await tick();
    const el = navEl?.querySelector<HTMLElement>(`[data-tab="${tab}"]`);
    if (!el || !navEl) return;
    const a = el.getBoundingClientRect();
    const b = navEl.getBoundingClientRect();
    ind = { x: a.left - b.left, y: a.top - b.top, w: a.width, h: a.height, ready: true };
  }

  $effect(() => {
    void tab;
    void pad.active;
    place();
  });

  $effect(() => {
    if (!navEl) return;
    const ro = new ResizeObserver(() => place());
    ro.observe(navEl);
    return () => ro.disconnect();
  });
  let query = $state("");
  let info = $state<{ id: string; cover: string | null } | null>(null);
  // The Store's entries live in one shared place (catalog.svelte.ts), so every list shows the same pictures.
  const storeItems = $derived(catalog.items);

  const infoGame = $derived(info ? lib.games.find((g) => g.id === info!.id) : undefined);
  const storeNames = $derived(Object.fromEntries(storeItems.map((i) => [i.id, i.name])));
  const source = $derived(setup.source === "local" ? "local" : "romm");

  /** Home and Library open game options beside a column of their games; other tabs go to Library. */
  const railTab = $derived(tab === "play" || tab === "library");
  /** A port or emulator opened from a list in the Store or Library: that list becomes its rail. */
  const appRail = $derived((tab === "store" || tab === "library") && !!appSheet.id && !!appSheet.rail);

  async function openInfo(g: Game, cover: string | null) {
    if (!railTab) {
      go("library");
      await tick();
    }
    // The same transition as a port's or emulator's info (state/focus.svelte.ts).
    const next = { id: g.id, cover };
    if (info) info = next;
    else await morphFocus(() => (info = next), g.id);
  }

  async function closeInfo() {
    const id = info?.id;
    if (!railTab) {
      info = null;
      return;
    }
    await morphFocus(() => (info = null));
    if (id) focusItem(document.querySelector<HTMLElement>(`[data-game-id="${CSS.escape(id)}"] [data-card]`), { preventScroll: true });
  }

  let searching = $state(false);
  /** Where a port's "every port of this game" link came from: Back returns there. */
  let returnTo = $state<{ tab: Tab; query: string; id: string; rail: StoreItem[] | null } | null>(null);
  /** The game whose ports the Store lists (that link), or none. */
  let storeGame = $state<GameRef | null>(null);
  function goBack() {
    const r = returnTo;
    returnTo = null;
    storeGame = null;
    if (!r) return;
    // A fade, like the hop there: another screen, not the same list gliding.
    void fadeSwap(() => {
      go(r.tab);
      query = r.query;
      showApp(r.id, undefined, r.rail ?? undefined);
    });
  }
  const installedIds = $derived(new Set(lib.apps.map((a) => a.id)));

  /** Shows one tab filtered by a search, e.g. a store entry or every game that matched. */
  function showFiltered(next: Tab, text: string) {
    searching = false;
    go(next);
    query = text;
    if (pad.active) queueMicrotask(() => focusFirst("main .item button, main [data-card], main button"));
  }

  function pick(r: Result) {
    if (r.kind !== "game") return showFiltered("store", r.title);
    searching = false;
    const g = lib.games.find((x) => x.id === r.id);
    if (!g) return;
    // The info panel fetches its large cover itself; show the cached one meanwhile.
    openInfo(g, coverSrc(g.cover));
  }

  function showAll(kind: ResultKind, text: string) {
    showFiltered(kind === "game" ? "library" : "store", text);
  }

  function go(next: Tab) {
    if (next === tab) return;
    const order = tabs.map((t) => t.id as Tab);
    dir = order.indexOf(next) > order.indexOf(tab) ? 1 : -1;
    tab = next;
    returnTo = null; // a Back to an earlier list belongs to the tab it was made in
    storeGame = null;
    info = null; // game options belong to the tab they were opened from
    query = "";
    if (pad.active) queueMicrotask(() => focusFirst("main [data-card], main button"));
  }

  // A port's details window asks for a game's info, or for every port of a game in the Store.
  $effect(() => {
    const id = nav.game;
    const game = nav.store;
    if (!id && !game) return;
    untrack(() => {
      nav.game = nav.store = null;
      // Remember the port that asked, so the Store's list of that game's ports can go back to it.
      // Only the first hop is kept: port → game's ports → port → game's ports… and Back on that
      // list always returns to where it started, never to a list in between.
      const back = returnTo ?? (game && appSheet.id ? { tab, query, id: appSheet.id, rail: appSheet.rail } : null);
      if (game) {
        // A fade to another screen (the game's ports), not a glide of this list.
        void fadeSwap(() => {
          hideApp();
          showFiltered("store", "");
          storeGame = game;
          returnTo = back;
        });
        return;
      }
      hideApp();
      const g = lib.games.find((x) => x.id === id);
      if (g) void openInfo(g, coverSrc(g.cover));
    });
  });

  $effect(() => {
    // A game asks for its saves (e.g. Android returned to Romora mid game): its info holds them.
    const id = lib.savesGameToSync;
    if (!id) return;
    untrack(() => {
      lib.savesGameToSync = null;
      const g = lib.games.find((x) => x.id === id);
      if (g) void openInfo(g, null).then(() => tick()).then(() => document.querySelector(".game-saves")?.scrollIntoView({ block: "start", behavior: "smooth" }));
    });
  });

  onMount(() => {
    listen();
    loadGames().then(() => {
      if (pad.active) focusFirst("main [data-card], main button");
    });
    loadApps();
    loadGithub(); // pulls synced settings when signed in
    // Console names first, so the Store's folders never show a bare slug.
    const names = api.consoleNames().then(registerConsoleNames).catch(() => {});
    const loadStore = () =>
      Promise.all([api.storeItems(), names])
        .then(([s]) => setCatalog(s))
        .catch(() => {});
    loadStore();
    // A newer catalog arrived in the background: new ports and emulators show up straight away.
    const offCatalog = onCatalogChanged(loadStore);
    // A game shortcut (another front end, the desktop) opened Romora: play that game.
    const offShortcuts = followLaunchRequests(openInfo);
    const offAction = onAction((a) => {
      // The Home detail panel opens on its primary action. Left (or Up, where the games run in a
      // strip above the panel) from there hands focus to the selected cover rail; moving right from a cover still uses normal spatial focus.
      if ((a === "left" || (a === "up" && matchMedia("(max-width: 800px)").matches)) && railTab && info && (document.activeElement as HTMLElement | null)?.matches("[data-primary]")) {
        focusItem(document.querySelector<HTMLElement>(`[data-home-card][data-game-id="${CSS.escape(info.id)}"] [data-card]`));
        return true;
      }
      if (a === "menu") {
        openSettings();
        return true;
      }
      if (a === "search") {
        // Not on top of a game's info or the way-to-play picker.
        if (!info && !lib.picking) searching = true;
        return true;
      }
      if (a === "prev" || a === "next") {
        const i = tabs.findIndex((t) => t.id === tab);
        go(tabs[(i + (a === "prev" ? -1 : 1) + tabs.length) % tabs.length].id);
        return true;
      }
      if (a === "back" && document.activeElement instanceof HTMLInputElement) {
        document.activeElement.blur();
        focusFirst("main [data-card], main button");
        return true;
      }
      // Back from any other tab returns home, like a console menu.
      if (a === "back" && tab !== "play") {
        go("play");
        return true;
      }
    });
    return () => {
      offCatalog();
      offShortcuts();
      offAction();
    };
  });

  const mac = $derived(platform.info.os === "macos");
</script>

  <div class="shell" class:home-screen={tab === "play" && !infoGame} class:home-focused={(railTab && !!infoGame) || appRail} style:--home-card-width={`${focusCard.width}px`} data-nav-scope={(railTab && !!infoGame) || appRail ? "" : undefined}>
  <header data-tauri-drag-region data-nav-bar>
    <nav class="tabs" aria-label="Sections" bind:this={navEl}>
      <span
        class="indicator"
        class:ready={ind.ready}
        style="transform: translate({ind.x}px, {ind.y}px); width: {ind.w}px; height: {ind.h}px"
      ></span>
      <span class="brand" aria-hidden="true"><Logo class="mark" /></span>
      {#if pad.active}<Glyph action="prev" />{/if}
      {#each tabs as t (t.id)}
        <button
          class="tab"
          data-tab={t.id}
          class:on={tab === t.id}
          aria-current={tab === t.id ? "page" : undefined}
          aria-label={t.id === "downloads" && activeCount() ? `Downloads, ${activeCount()} running` : t.label}
          onclick={() => go(t.id)}
        >
          <TabIcon name={t.id} />
          <span class="label">{t.label}</span>
          {#if t.id === "downloads" && activeCount() > 0}<span class="count">{activeCount()}</span>{/if}
        </button>
      {/each}
      {#if pad.active}<Glyph action="next" />{/if}
    </nav>
    <div class="tools">
      <div class="search">
        <button class="field trigger" onclick={() => (searching = true)} aria-label="Search games, ports and emulators" title="Search">
          <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="M16 16l4.5 4.5" /></svg>
          <span class="label" class:muted={!query}>{query || "Search"}</span>
          {#if pad.active}<Glyph action="search" />{:else if !query}<kbd>{mac ? "⌘" : "Ctrl"} K</kbd>{/if}
        </button>
        {#if query}
          <button class="clear" onclick={() => (query = "")} aria-label="Clear search" title="Clear search">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7l10 10M17 7L7 17" /></svg>
          </button>
        {/if}
      </div>
      {#if romm.state !== "off"}
        <!-- Is RomM reachable and signed in? Opens Settings › RomM, which says more. -->
        <button class="btn ghost romm-status" onclick={() => openSettings("romm")} title={romm.message || rommLabel} aria-label={`${rommLabel}. ${romm.message}`}>
          <StatusDot state={romm.state} />
          <span class="label">RomM</span>
        </button>
      {/if}
      <button class="btn ghost square" onclick={() => refreshAll()} title="Refresh the library and reconnect to RomM" aria-label="Refresh library" disabled={refresh.running}>
        <svg viewBox="0 0 24 24" class:spin={refresh.running || lib.loading}><path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5" /></svg>
      </button>
      <button class="btn ghost square" onclick={() => openSettings()} title="Settings" aria-label="Settings">
        <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3" /><path d="m9 3-.5 2-1.6.9-2-.6-3 5.2 1.5 1.5v2L2 15.5l3 5.2 2-.6 1.6.9.5 2h6l.5-2 1.6-.9 2 .6 3-5.2-1.5-1.5v-2L22 10.5l-3-5.2-2 .6-1.6-.9L15 3z" transform="translate(1 0) scale(.92)" /></svg>
      </button>
    </div>
  </header>

  <main class:padded={pad.active}>
    {#key tab}
    <div class="view" in:fly={{ x: 28 * dir, duration: 260, opacity: 0 }}>
    {#if tab === "play"}
      <PlayTab {query} focusId={tab === "play" ? info?.id : undefined} onInfo={openInfo} onBrowse={() => go("library")} />
    {:else if tab === "library"}
      <LibraryTab {query} {source} {storeNames} items={storeItems} focusId={info?.id} onInfo={openInfo} onStore={() => go("store")} />
    {:else if tab === "store"}
      <StoreTab {query} game={storeGame} items={storeItems} onBack={returnTo ? goBack : storeGame ? () => (storeGame = null) : undefined} />
    {:else}
      <DownloadsTab {query} />
    {/if}
    </div>
    {/key}
  </main>
  {#if railTab && info && infoGame}
    {#key infoGame.id}
      <GameInfo
        game={infoGame}
        cover={info.cover}
        homeFocus={true}
        downloading={lib.progress[infoGame.id] !== undefined}
        onClose={closeInfo}
        onDownload={() => askDownload(infoGame)}
        onCancelDownload={() => cancelDownload(infoGame.id)}
        onPlay={() => (playGame(infoGame), closeInfo())}
        onDelete={() => (removeGame(infoGame), closeInfo())}
      />
    {/key}
  {/if}
  {#if appSheet.id}
    {@const sheetItem = catalogItem(appSheet.id) ?? appSheet.item}
    {#if sheetItem}
      {#key sheetItem.id}<AppInfo item={sheetItem} rail={appRail} canInstall={!(inApp && !platform.info.capabilities.managed_app_installation)} onClose={() => closeApp()} />{/key}
    {/if}
  {/if}
</div>


{#if lib.saveQuestion}
  {@const ask = lib.saveQuestion}
  {#key ask}<SaveQuestionDialog game={ask.game} question={ask.question} onAnswer={ask.answer} />{/key}
{:else if lib.saveConvert}
  {@const ask = lib.saveConvert}
  <SaveConvertDialog game={ask.game} plan={ask.plan} onAnswer={ask.answer} />
{:else if lib.biosHelp}
  {@const help = lib.biosHelp}
  <BiosHelp
    game={help.game}
    missing={help.missing}
    onRetry={async () => {
      const still = await api.setupGame(help.gameId, lib.installs[help.gameId]?.choice ?? null);
      if (!still) dismissInstall(help.gameId);
      return still;
    }}
    onClose={() => (lib.biosHelp = null)}
  />
{:else if searching}
  <Search
    games={lib.games}
    items={storeItems}
    installed={installedIds}
    initial={query}
    onPick={pick}
    onShowAll={showAll}
    onClose={() => (searching = false)}
  />
{:else if lib.picking}
  {@const picking = lib.picking}
  <PlayPicker game={picking} onConfirm={(option, name) => prepareGame(picking, option, name)} onClose={() => (lib.picking = null)} />
{:else}
  <HintBar
    hints={[
      { action: "confirm", label: "Select" },
      ...(tab === "play" || tab === "library" ? [{ action: "options" as const, label: "Info" }] : []),
      { action: "next", label: "Tabs" },
      { action: "search", label: "Search" },
      ...(tab !== "play" ? [{ action: "back" as const, label: "Home" }] : []),
      { action: "menu", label: "Settings" },
    ]}
  />
{/if}

<style>
  .shell {
    max-width: 1320px;
    margin: 0 auto;
    padding: 8px 28px 40px;
    /* Cards gliding between the grid and the options rail never make the page scroll sideways. */
    overflow-x: clip;
  }
  .shell.home-screen {
    position: relative;
    isolation: isolate;
    display: flex;
    flex-direction: column;
    max-width: none;
    height: calc(100dvh - var(--titlebar, 0px) - var(--previewbar, 0px) - var(--safe-top) - var(--safe-bottom));
    padding: 12px clamp(20px, 3.5vw, 72px) 20px;
    overflow: clip;
  }
  .home-screen header { flex: none; margin-bottom: 0; }
  .home-screen main { flex: 1; min-height: 0; padding-bottom: 0; }
  .home-screen .view { height: 100%; }
  .home-screen:has(main.padded) { padding-bottom: 64px; }
  @media (max-width: 600px) {
    .shell.home-screen { padding: 12px 14px calc(88px + var(--safe-bottom)); }
    .home-screen:has(main.padded) { padding-bottom: calc(88px + var(--safe-bottom)); }
  }
  .home-focused main { position: relative; z-index: 12; width: var(--home-card-width); min-height: 0; margin-left: 0; margin-right: 0; }
  .home-focused .view { width: 100%; }
  .home-focused :global(.home-collection) { min-height: 60vh; }
  /* Narrow screens: header steps aside, games become a strip on top, options fill the rest. */
  @media (max-width: 800px) {
    .shell.home-focused { display: flex; flex-direction: column; height: calc(100vh - var(--safe-top) - var(--safe-bottom)); height: calc(100dvh - var(--safe-top) - var(--safe-bottom)); padding-bottom: 0; }
    .home-focused header { display: none; }
    .home-focused main { flex: none; width: 100%; margin: 0; z-index: 12; }
  }
  /* One row at every width: the tabs keep their size, the tools take what is left and the
     search field shrinks, then folds to an icon (container query on .tools). */
  header {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 18px;
    margin-bottom: 26px;
  }
  .brand :global(.mark) {
    height: 30px;
    display: block;
  }
  .tabs {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .indicator {
    position: absolute;
    top: 0;
    left: 0;
    border-radius: 999px;
    background: var(--surface-2);
    pointer-events: none;
    visibility: hidden;
  }
  .indicator.ready {
    visibility: visible;
    transition:
      transform 0.38s cubic-bezier(0.3, 0.8, 0.25, 1),
      width 0.38s cubic-bezier(0.3, 0.8, 0.25, 1),
      height 0.38s cubic-bezier(0.3, 0.8, 0.25, 1),
      border-radius 0.38s;
  }
  .tab {
    position: relative;
    z-index: 1;
    border: 0;
    background: transparent;
  }
  /* An opaque tile, like the app icon: dark with a green dot, or green when Play is open.
     The sliding highlight tucks in behind it. */
  .brand {
    z-index: 2;
    padding: 8px;
    margin-right: 10px;
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    display: inline-flex;
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    border-radius: 999px;
    padding: 9px 18px;
    font-weight: 600;
    color: var(--muted);
    transition: color 0.25s;
  }
  .tab:hover,
  .tab:focus-visible,
  .tab.on {
    color: var(--text);
  }
  .tab {
    white-space: nowrap;
  }
  .count {
    display: inline-grid;
    place-items: center;
    min-width: 20px;
    height: 20px;
    padding: 0 6px;
    margin-left: 6px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: var(--font-xs);
    font-weight: 700;
    vertical-align: 1px;
  }
  .tabs :global(.pill),
  .tabs :global(.glyph) {
    position: relative;
    z-index: 1;
    margin: 0 6px;
  }
  .tools {
    container: tools / inline-size;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    min-width: 0;
  }
  .tools > .btn {
    flex: none;
  }
  .romm-status {
    gap: 7px;
    height: 40px; /* as tall as the square buttons beside it */
    padding: 0 12px;
    font-size: var(--font-caption);
    font-weight: 600;
    color: var(--muted);
  }
  @container tools (max-width: 300px) {
    .romm-status .label { display: none; }
  }
  .search {
    position: relative;
    flex: 0 1 240px;
    min-width: 0;
  }
  /* Too little room for a field: just the magnifier, same size as the buttons beside it. */
  @container tools (max-width: 230px) {
    .search {
      flex: none;
    }
    .trigger {
      padding: 10px;
      gap: 0;
    }
    .trigger .label,
    .trigger kbd,
    .trigger :global(.glyph),
    .clear {
      display: none;
    }
    .search:has(.clear) .trigger {
      padding-right: 10px;
      border-color: var(--accent);
    }
    .trigger svg {
      width: 20px;
      height: 20px;
    }
  }
  .trigger {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    text-align: left;
    cursor: text;
  }
  .trigger:hover {
    border-color: var(--faint);
  }
  .trigger svg,
  .clear svg {
    width: 18px;
    height: 18px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    color: var(--muted);
  }
  .trigger .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .search:has(.clear) .trigger {
    padding-right: 40px;
  }
  .clear {
    position: absolute;
    right: 4px;
    top: 50%;
    transform: translateY(-50%);
    border: 0;
    background: transparent;
    padding: 7px;
    border-radius: var(--radius-sm);
    display: grid;
  }
  .clear:hover {
    background: var(--surface-2);
  }
  kbd {
    font: inherit;
    font-size: var(--font-xs);
    font-weight: 600;
    color: var(--muted);
    background: var(--surface-2);
    border-radius: var(--radius-xs);
    padding: 2px 6px;
  }
  .square {
    padding: 10px;
  }
  .square svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    display: block;
  }
  .spin {
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .padded {
    padding-bottom: 56px;
  }
  @media (max-width: 900px) {
    .tab .label { display: none; }
    .tab { padding: 10px 14px; }
  }
  @media (pointer: coarse) {
    kbd {
      display: none;
    }
  }
  @media (max-width: 600px) {
    .shell {
      padding: 12px 14px 32px;
    }
    header {
      grid-template-columns: 1fr;
      gap: 12px;
    }
    .brand :global(.mark) {
      height: 26px;
    }
    .search {
      flex: 1;
    }
    /* Phones: the sections live in a bar along the bottom, in thumb reach; search, refresh
       and settings stay on top. */
    .shell {
      padding-bottom: calc(84px + var(--safe-bottom));
    }
    .tabs {
      position: fixed;
      left: 0;
      right: 0;
      bottom: 0;
      z-index: 25; /* above sticky bars in the page, below dialogs */
      justify-content: space-around;
      gap: 0;
      padding: 6px 8px calc(6px + var(--safe-bottom));
      background: color-mix(in srgb, var(--surface) 92%, transparent);
      backdrop-filter: blur(16px);
      border-top: 1px solid var(--line);
    }
    /* Settings is its own screen: the bar steps aside while it is open. */
    :global(body:has(.settings)) .tabs {
      display: none;
    }
    .tabs .brand,
    .tabs :global(.glyph) {
      display: none;
    }
    .tab {
      flex: 1;
      flex-direction: column;
      gap: 3px;
      padding: 7px 4px;
      border-radius: var(--radius);
      font-size: var(--font-2xs);
    }
    .tab .label {
      display: block;
    }
    /* Home in the thumb's middle: Store, Library, Home, Downloads. */
    .tab[data-tab="store"] { order: 1; }
    .tab[data-tab="library"] { order: 2; }
    .tab[data-tab="play"] { order: 3; }
    .tab[data-tab="downloads"] { order: 4; }
    .tab .count {
      position: absolute;
      top: 2px;
      left: calc(50% + 6px);
      margin: 0;
    }
  }
</style>
