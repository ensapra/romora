<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { fade } from "svelte/transition";
  import { refreshAll } from "$lib/state/refresh.svelte";
  import { openSettings } from "$lib/state/settingsWindow.svelte";
  import { api, inApp, onCatalogChanged, type Game, type GameRef, type SetupState, type StoreItem } from "$lib/api/api";
  import { coverSrc } from "$lib/state/artwork.svelte";
  import GameInfo from "$lib/features/info/GameInfo.svelte";
  import PlayPicker from "$lib/features/play/PlayPicker.svelte";
  import Header from "./Header.svelte";
  import Search from "./Search.svelte";
  import { TABS, type Tab } from "./tabs";
  import type { Result, ResultKind } from "$lib/utils/search";
  import { fadeSwap, focusCard, focusCardOf, focusPane, morphFocus } from "$lib/state/focus.svelte";
  import { controls } from "$lib/input/controls.svelte";
  import { focusSoon } from "$lib/input/focus";
  import { input } from "$lib/input/input.svelte";
  import { enterPlace } from "$lib/input/memory";
  import { loadGithub } from "$lib/state/github.svelte";
  import { platform } from "$lib/platform/platform.svelte";
  import "$lib/state/settingsSync.svelte";
  import { followLaunchRequests } from "$lib/state/shortcuts.svelte";
  import BiosHelp from "./BiosHelp.svelte";
  import SaveConvertDialog from "$lib/features/play/SaveConvertDialog.svelte";
  import ReinstallDialog from "$lib/features/info/ReinstallDialog.svelte";
  import UninstallAnywayDialog from "$lib/features/info/UninstallAnywayDialog.svelte";
  import SaveQuestionDialog from "$lib/features/play/SaveQuestionDialog.svelte";
  import { cancelDownload } from "$lib/state/downloads.svelte";
  import { askDownload, dismissInstall, prepareGame } from "$lib/state/installs.svelte";
  import { listen } from "$lib/state/listen.svelte";
  import { followGameArt } from "$lib/state/secondScreen.svelte";
  import { playGame } from "$lib/state/play.svelte";
  import { removeGame } from "$lib/state/removal.svelte";
  import { lib, loadApps, loadGames } from "$lib/state/state.svelte";
  import PlayTab from "$lib/features/play/PlayTab.svelte";
  import LibraryTab from "$lib/features/library/LibraryTab.svelte";
  import StoreTab from "$lib/features/store/StoreTab.svelte";
  import DownloadsTab from "$lib/features/downloads/DownloadsTab.svelte";
  import { appSheet, catalog, catalogItem, closeApp, hideApp, loadCatalog, nav, showApp } from "$lib/state/catalog.svelte";
  import AppInfo from "$lib/features/info/AppInfo.svelte";

  let { setup }: { setup: SetupState } = $props();
  let tab = $state<Tab>("play");
  let query = $state("");
  let info = $state<{ id: string; cover: string | null } | null>(null);
  // The Store's entries live in one shared place (catalog.svelte.ts), so every list shows the same pictures.
  const storeItems = $derived(catalog.items);

  const infoGame = $derived(info ? lib.games.find((g) => g.id === info!.id) : undefined);
  followGameArt(() => infoGame?.id ?? null);
  const storeNames = $derived(Object.fromEntries(storeItems.map((i) => [i.id, i.name])));
  const source = $derived(setup.source === "local" ? "local" : "romm");

  /** Home and Library open game options beside a column of their games; other tabs go to Library. */
  const railTab = $derived(tab === "play" || tab === "library");
  /** A port or emulator opened from a list in the Store or Library: that list becomes its rail. */
  const appRail = $derived((tab === "store" || tab === "library") && !!appSheet.id && !!appSheet.rail);

  /** A game's, port's or emulator's info is open beside its list, over the rest of the app. */
  const focused = $derived((railTab && !!infoGame) || appRail);

  async function openInfo(g: Game, cover: string | null) {
    if (!railTab) {
      go("library");
      await tick();
    }
    // The same transition as a port's or emulator's info (state/focus.svelte.ts).
    const next = { id: g.id, cover };
    if (info?.id === g.id) focusPane();
    else if (info) info = next;
    else await morphFocus(() => (info = next), g.id);
  }

  async function closeInfo() {
    const id = info?.id;
    await morphFocus(() => (info = null), undefined, () => focusCardOf(id));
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
    focusPage();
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
    tab = next;
    returnTo = null; // a Back to an earlier list belongs to the tab it was made in
    storeGame = null;
    info = null; // game options belong to the tab they were opened from
    query = "";
    // Back where the player left this tab.
    if (input.mode !== "pointer") void tick().then(() => enterPlace([`tab:${next}`, `${next}:consoles`], PAGE_ITEMS));
  }
  const step = (by: 1 | -1) => go(TABS[(TABS.findIndex((t) => t.id === tab) + by + TABS.length) % TABS.length].id);

  // Where a page starts with a controller or the keyboard.
  const PAGE_ITEMS = "main [data-card], main button, main input";
  function focusPage() {
    if (input.mode !== "pointer") void tick().then(() => focusSoon(PAGE_ITEMS));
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

  onMount(() => {
    listen();
    loadGames().then(() => {
      focusPage();
    });
    loadApps();
    loadGithub(); // pulls synced settings when signed in
    void loadCatalog();
    // A newer catalog arrived in the background: new ports and emulators show up straight away.
    const offCatalog = onCatalogChanged(loadCatalog);
    // A game shortcut (another front end, the desktop) opened Romora: play that game.
    const offShortcuts = followLaunchRequests(openInfo);
    return () => {
      offCatalog();
      offShortcuts();
    };
  });
</script>

<div
  class="shell"
  class:home-screen={tab === "play" && !infoGame}
  class:home-focused={focused}
  style:--home-card-width={`min(${focusCard.width}px, 100vw - 660px)`}
  data-nav-scope={focused ? "" : undefined}
  use:controls={{
    anywhere: true,
    // An open game or port has these to itself (InfoPane.svelte).
    prev: focused ? null : { label: "Tabs", run: () => step(-1) },
    next: focused ? null : { run: () => step(1) },
    back: focused || tab === "play" ? null : { label: "Home", run: () => go("play") },
    search: focused ? null : { label: "Search", run: () => (searching = true) },
    secondary: focused ? null : { label: "Refresh", run: refreshAll },
    refresh: { run: refreshAll },
    menu: { label: "Settings", run: () => openSettings() },
  }}
>
  <Header {tab} {query} inert={focused} onTab={go} onSearch={() => (searching = true)} onClear={() => (query = "")} />

  <main>
    {#key tab}
    <div class="view" data-nav-place="tab:{tab}" in:fade={{ duration: 160 }}>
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

{#if lib.uninstallAnyway}
  <!-- On its own: it can come up while the question below that led to it is still open. -->
  {@const ask = lib.uninstallAnyway}
  {#key ask}<UninstallAnywayDialog name={ask.name} why={ask.why} onAnswer={ask.answer} />{/key}
{/if}
{#if lib.saveQuestion}
  {@const ask = lib.saveQuestion}
  {#key ask}<SaveQuestionDialog game={ask.game} question={ask.question} onAnswer={ask.answer} />{/key}
{:else if lib.saveConvert}
  {@const ask = lib.saveConvert}
  <SaveConvertDialog game={ask.game} plan={ask.plan} onAnswer={ask.answer} />
{:else if lib.reinstalls.length}
  {#key lib.reinstalls[0]}<ReinstallDialog {...lib.reinstalls[0]} onClose={() => lib.reinstalls.shift()} />{/key}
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
{/if}

<style>
  .shell {
    /* The sides of every page, and of the top bar. The pages but Home stop at a readable width
       (--edge); the bar stays where it is on all of them. */
    --side: clamp(20px, 3.5vw, 72px);
    --edge: max(var(--side), calc((100vw - 1264px) / 2));
    padding: 12px var(--edge) 40px;
    /* Cards gliding between the grid and the options rail never make the page scroll sideways. */
    overflow-x: clip;
  }
  .shell.home-screen {
    /* What the hints add at the foot. Home's Play button gives it back while a controller hides it (HomeShelf.svelte). */
    --hints-room: calc(var(--hints-height) - 8px);
    position: relative;
    isolation: isolate;
    display: flex;
    flex-direction: column;
    height: calc(100dvh - var(--titlebar, 0px) - var(--previewbar, 0px) - var(--safe-top) - var(--safe-bottom));
    /* The row of games runs through its sides to the screen's edges (HomeShelf.svelte). */
    --edge: var(--side);
    padding: 12px var(--edge) 20px;
    overflow: clip;
  }
  .home-screen main { flex: 1; min-height: 0; padding-bottom: 0; }
  .home-screen .view { height: 100%; }
  :global(body.hints) .home-screen { padding-bottom: calc(20px + var(--hints-room)); }
  @media (max-width: 600px) {
    .shell.home-screen { --hints-room: 28px; padding: 12px var(--side) calc(88px + var(--safe-bottom)); }
    :global(body.hints) .shell.home-screen { padding-bottom: calc(88px + var(--hints-room) + var(--safe-bottom)); }
  }
  .home-focused main { position: relative; z-index: 12; width: var(--home-card-width); min-height: 0; margin-left: 0; margin-right: 0; }
  .home-focused .view { width: 100%; }
  .home-focused :global(.home-collection) { min-height: 60vh; }
  /* Narrow screens: header steps aside, games become a strip on top, options fill the rest. */
  @media (max-width: 800px) {
    .shell.home-focused { display: flex; flex-direction: column; height: calc(100vh - var(--safe-top) - var(--safe-bottom)); height: calc(100dvh - var(--safe-top) - var(--safe-bottom)); padding-bottom: 0; }
    .home-focused main { flex: none; width: 100%; margin: 0; z-index: 12; }
  }
  /* The last row scrolls clear of the hints. */
  :global(body.hints) .shell:not(.home-screen) { padding-bottom: calc(40px + var(--hints-height)); }
  @media (max-width: 600px) {
    .shell { --side: 14px; padding: 12px var(--edge) calc(84px + var(--safe-bottom)); }
    :global(body.hints) .shell:not(.home-screen) { padding-bottom: calc(124px + var(--safe-bottom)); }
  }
  /* An open game's page runs to the foot of the screen, under the hints; it keeps its own end clear of them. */
  @media (max-width: 800px) { :global(body.hints) .shell.home-focused.home-focused { padding-bottom: 0; } }
</style>
