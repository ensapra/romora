<script lang="ts">
  import { onMount, tick } from "svelte";
  import { fly } from "svelte/transition";
  import { api, type Game, type SetupState, type StoreItem } from "./api";
  import { coverSrc } from "./artwork.svelte";
  import Logo from "./Logo.svelte";
  import TabIcon from "./TabIcon.svelte";
  import GameInfo from "./GameInfo.svelte";
  import PlayPicker from "./PlayPicker.svelte";
  import Glyph from "./Glyph.svelte";
  import HintBar from "./HintBar.svelte";
  import Search from "./Search.svelte";
  import type { Result, ResultKind } from "./search";
  import { animateLayout, captureLayout } from "./focusMotion";
  import { focusFirst, onAction, pad } from "./gamepad.svelte";
  import { loadGithub } from "./github.svelte";
  import { platform } from "./platform.svelte";
  import "./settingsSync.svelte";
  import BiosHelp from "./BiosHelp.svelte";
  import {
    activeCount,
    askDownload,
    cancelDownload,
    dismissInstall,
    lib,
    listen,
    loadApps,
    loadGames,
    playGame,
    prepareGame,
    removeGame,
  } from "./state.svelte";
  import PlayTab from "./tabs/PlayTab.svelte";
  import LibraryTab from "./tabs/LibraryTab.svelte";
  import SavesTab from "./tabs/SavesTab.svelte";
  import StoreTab from "./tabs/StoreTab.svelte";
  import DownloadsTab from "./tabs/DownloadsTab.svelte";

  let { setup, onOpenSettings }: { setup: SetupState; onOpenSettings: () => void } = $props();

  const tabs = [
    { id: "play", label: "Home" },
    { id: "library", label: "Library" },
    { id: "saves", label: "Saves" },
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
  let homeCardWidth = $state(180);
  let storeItems = $state<StoreItem[]>([]);

  const infoGame = $derived(info ? lib.games.find((g) => g.id === info!.id) : undefined);
  const storeNames = $derived(Object.fromEntries(storeItems.map((i) => [i.id, i.name])));
  const source = $derived(setup.source === "local" ? "local" : "romm");

  async function openInfo(g: Game, cover: string | null) {
    const before = tab === "play" ? captureLayout(document, "[data-home-card]") : [];
    if (tab === "play" && !info) {
      homeCardWidth = document.querySelector<HTMLElement>(`[data-home-card][data-game-id="${CSS.escape(g.id)}"]`)?.getBoundingClientRect().width ?? homeCardWidth;
    }
    info = { id: g.id, cover };
    if (tab === "play") {
      await animateLayout(before);
    }
  }

  async function closeInfo() {
    const before = tab === "play" ? captureLayout(document, "[data-home-card]") : [];
    const id = info?.id;
    info = null;
    if (tab === "play") {
      await tick();
      if (id) document.querySelector<HTMLElement>(`[data-game-id="${CSS.escape(id)}"] [data-card]`)?.focus({ preventScroll: true });
      await animateLayout(before);
    }
  }

  let searching = $state(false);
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
    query = "";
    if (pad.active) queueMicrotask(() => focusFirst("main [data-card], main button"));
  }

  $effect(() => {
    if (lib.savesGameToSync) go("saves");
  });

  onMount(() => {
    listen();
    loadGames().then(() => {
      if (pad.active) focusFirst("main [data-card], main button");
    });
    loadApps();
    loadGithub(); // pulls synced settings when signed in
    api.storeItems().then((s) => (storeItems = s)).catch(() => {});
    return onAction((a) => {
      // The Home detail panel opens on its primary action. Left from there hands focus to
      // the selected cover rail; moving right from a cover still uses normal spatial focus.
      if (a === "left" && tab === "play" && info && (document.activeElement as HTMLElement | null)?.matches("[data-primary]")) {
        document.querySelector<HTMLElement>(`[data-home-card][data-game-id="${CSS.escape(info.id)}"] [data-card]`)?.focus();
        return true;
      }
      if (a === "menu") {
        onOpenSettings();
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
  });

  const mac = $derived(platform.info.os === "macos");
</script>

  <div class="shell" class:home-focused={tab === "play" && !!infoGame} style:--home-card-width={`${homeCardWidth}px`} data-nav-scope={tab === "play" && !!infoGame ? "" : undefined}>
  <header data-tauri-drag-region>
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
      <button class="btn ghost square" onclick={() => loadGames(true)} title="Refresh library" aria-label="Refresh library" disabled={lib.loading}>
        <svg viewBox="0 0 24 24" class:spin={lib.loading}><path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5" /></svg>
      </button>
      <button class="btn ghost square" onclick={onOpenSettings} title="Settings" aria-label="Settings">
        <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3" /><path d="M12 2v3M12 19v3M4.2 4.2l2.1 2.1M17.7 17.7l2.1 2.1M2 12h3M19 12h3M4.2 19.8l2.1-2.1M17.7 6.3l2.1-2.1" /></svg>
      </button>
    </div>
  </header>

  {#if lib.notice}
    <div class="notice">
      <span>{lib.notice}</span>
      {#if lib.noticeAction?.for === lib.notice}
        <button class="btn ghost" onclick={() => lib.noticeAction?.run()}>{lib.noticeAction?.label}</button>
      {/if}
      <button class="btn ghost" onclick={() => ((lib.notice = ""), (lib.noticeAction = null))}>Dismiss</button>
    </div>
  {/if}

  {#if lib.playing}
    {@const g = lib.games.find((x) => x.id === lib.playing?.id)}
    <div class="playing" role="status">
      <span class="pulse" aria-hidden="true"></span>
      <span>
        {#if lib.playing.stage === "preparing"}Getting {g?.name ?? "the game"} ready{lib.playing.with ? ` with ${lib.playing.with}` : ""}…
        {:else if lib.playing.stage === "syncing"}Syncing saves for {g?.name ?? "the game"}…
        {:else}Playing {g?.name ?? "a game"}{lib.playing.with ? ` with ${lib.playing.with}` : ""}. Saves sync when it closes.{/if}
      </span>
    </div>
  {/if}

  <main class:padded={pad.active}>
    {#key tab}
    <div class="view" in:fly={{ x: 28 * dir, duration: 260, opacity: 0 }}>
    {#if tab === "play"}
      <PlayTab {query} focusId={tab === "play" ? info?.id : undefined} onInfo={openInfo} onBrowse={() => go("library")} />
    {:else if tab === "library"}
      <LibraryTab {query} {source} {storeNames} onInfo={openInfo} onStore={() => go("store")} />
    {:else if tab === "saves"}
      <SavesTab {query} {source} targetGameId={lib.savesGameToSync} />
    {:else if tab === "store"}
      <StoreTab {query} items={storeItems} />
    {:else}
      <DownloadsTab {query} />
    {/if}
    </div>
    {/key}
  </main>
  {#if tab === "play" && info && infoGame}
    {#key infoGame.id}
      <GameInfo
        game={infoGame}
        cover={info.cover}
        homeFocus={true}
        downloading={lib.progress[infoGame.id] !== undefined}
        onClose={closeInfo}
        onDownload={() => (askDownload(infoGame), closeInfo())}
        onCancelDownload={() => cancelDownload(infoGame.id)}
        onPlay={() => (playGame(infoGame), closeInfo())}
        onDelete={() => (removeGame(infoGame), closeInfo())}
      />
    {/key}
  {/if}
</div>

{#if lib.biosHelp}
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
{:else if info && infoGame && tab !== "play"}
  {#key infoGame.id}
    <GameInfo
      game={infoGame}
      cover={info.cover}
      homeFocus={false}
      downloading={lib.progress[infoGame.id] !== undefined}
      onClose={closeInfo}
      onDownload={() => (askDownload(infoGame), closeInfo())}
      onCancelDownload={() => cancelDownload(infoGame.id)}
      onPlay={() => (playGame(infoGame), closeInfo())}
      onDelete={() => (removeGame(infoGame), closeInfo())}
    />
  {/key}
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
  }
  .home-focused main { position: relative; z-index: 12; width: var(--home-card-width); min-height: calc(100vh - 150px); margin-left: 0; margin-right: 0; }
  .home-focused .view { width: 100%; }
  .home-focused :global(.home-collection) { min-height: 60vh; }
  .home-focused :global(.home-grid .home-card) { transform-origin: left center; }
  @media (max-width: 640px) {
    .home-focused main { z-index: 12; min-height: calc(100vh - 110px); margin: 0; }
    .home-focused :global(.home-collection) { max-height: calc(100vh - 120px); }
    .home-focused :global(.home-grid) { grid-template-columns: var(--home-card-width); gap: 10px; width: var(--home-card-width); }
  }
  @media (min-width: 641px) and (max-width: 800px) {
    .home-focused main { width: var(--home-card-width); }
    .home-focused :global(.home-collection) { max-height: calc(100vh - 120px); }
    .home-focused :global(.home-grid) { grid-template-columns: var(--home-card-width); gap: 10px; width: var(--home-card-width); }
  }
  header {
    display: grid;
    grid-template-columns: 1fr auto;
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
    border-radius: 14px;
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
    font-size: 0.72rem;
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
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .search {
    position: relative;
    width: 240px;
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
    border-radius: 8px;
    display: grid;
  }
  .clear:hover {
    background: var(--surface-2);
  }
  kbd {
    font: inherit;
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--muted);
    background: var(--surface-2);
    border-radius: 6px;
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
  .notice {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    background: var(--surface);
    border-left: 3px solid var(--danger);
    border-radius: 10px;
    padding: 8px 8px 8px 14px;
    margin-bottom: 18px;
    font-size: 0.9rem;
  }
  .playing {
    display: flex;
    align-items: center;
    gap: 12px;
    background: var(--surface);
    border-left: 3px solid var(--accent);
    border-radius: 10px;
    padding: 10px 14px;
    margin-bottom: 18px;
    font-size: 0.9rem;
  }
  .pulse {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
    animation: beat 1.2s ease-in-out infinite;
  }
  @keyframes beat {
    50% {
      transform: scale(0.5);
    }
  }
  .padded {
    padding-bottom: 56px;
  }
  @media (max-width: 980px) {
    .search {
      width: 180px;
    }
  }
  @media (max-width: 1050px) {
    header { grid-template-columns: minmax(0, 1fr); gap: 10px; }
    .tools { justify-content: flex-end; }
  }
  @media (max-width: 800px) {
    .tab .label { display: none; }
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
      width: auto;
    }
    .tab {
      padding: 8px 10px;
    }
    /* Keep all sections available while fitting five tabs on a phone. */
    .tab .label {
      display: none;
    }
  }
</style>
