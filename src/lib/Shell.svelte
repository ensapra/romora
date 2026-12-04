<script lang="ts">
  import { onMount, tick } from "svelte";
  import { fly } from "svelte/transition";
  import { api, type Game, type SetupState, type StoreItem } from "./api";
  import Logo from "./Logo.svelte";
  import GameInfo from "./GameInfo.svelte";
  import PlayPicker from "./PlayPicker.svelte";
  import Glyph from "./Glyph.svelte";
  import HintBar from "./HintBar.svelte";
  import { focusFirst, onAction, pad } from "./gamepad.svelte";
  import { loadGithub } from "./github.svelte";
  import "./settingsSync.svelte";
    import { askDownload, lib, listen, loadApps, loadGames, playGame, prepareGame, removeGame } from "./state.svelte";
  import PlayTab from "./tabs/PlayTab.svelte";
  import LibraryTab from "./tabs/LibraryTab.svelte";
  import SavesTab from "./tabs/SavesTab.svelte";
  import StoreTab from "./tabs/StoreTab.svelte";

  let { setup, onOpenSettings }: { setup: SetupState; onOpenSettings: () => void } = $props();
  /** Typed into a notice that asks for the RomM password. */
  let noticePassword = $state("");

  const tabs = [
    { id: "play", label: "Play" },
    { id: "library", label: "Library" },
    { id: "saves", label: "Saves" },
    { id: "store", label: "Store" },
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
  let storeItems = $state<StoreItem[]>([]);

  const infoGame = $derived(info ? lib.games.find((g) => g.id === info!.id) : undefined);
  const storeNames = $derived(Object.fromEntries(storeItems.map((i) => [i.id, i.name])));
  const source = $derived(setup.source === "local" ? "local" : "romm");

  function openInfo(g: Game, cover: string | null) {
    info = { id: g.id, cover };
  }

  function go(next: Tab) {
    if (next === tab) return;
    const order = tabs.map((t) => t.id as Tab);
    dir = order.indexOf(next) > order.indexOf(tab) ? 1 : -1;
    tab = next;
    query = "";
    if (pad.active) queueMicrotask(() => focusFirst("main [data-card], main button"));
  }

  onMount(() => {
    listen();
    loadGames().then(() => {
      if (lib.games.some((g) => g.downloaded) === false) tab = "library";
      if (pad.active) focusFirst("main [data-card], main button");
    });
    loadApps();
    loadGithub(); // pulls synced settings when signed in
    api.storeItems().then((s) => (storeItems = s)).catch(() => {});
    return onAction((a) => {
      if (a === "menu") {
        onOpenSettings();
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

  const placeholder = $derived(
    { play: "Search ready games", library: "Search your library", saves: "Search saves", store: "Search ports and emulators" }[tab],
  );
</script>

<div class="shell">
  <header data-tauri-drag-region>
    <nav class="tabs" aria-label="Sections" bind:this={navEl}>
      <span
        class="indicator"
        class:ready={ind.ready}
        style="transform: translate({ind.x}px, {ind.y}px); width: {ind.w}px; height: {ind.h}px"
      ></span>
      <button class="home" data-tab="play" class:on={tab === "play"} aria-current={tab === "play" ? "page" : undefined} onclick={() => go("play")} title="Play" aria-label="Play">
        <Logo class="mark" />
      </button>
      {#if pad.active}<Glyph action="prev" />{/if}
      {#each tabs.filter((t) => t.id !== "play") as t (t.id)}
        <button class="tab" data-tab={t.id} class:on={tab === t.id} aria-current={tab === t.id ? "page" : undefined} onclick={() => go(t.id)}>
          {t.label}
        </button>
      {/each}
      {#if pad.active}<Glyph action="next" />{/if}
    </nav>
    <div class="tools">
      <input class="field search" type="search" placeholder={placeholder} bind:value={query} />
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
        {#if lib.noticeAction.password}
          <form class="notice-form" onsubmit={(e) => (e.preventDefault(), lib.noticeAction?.run(noticePassword), (noticePassword = ""))}>
            <input type="password" placeholder="RomM password" aria-label="RomM password" bind:value={noticePassword} />
            <button class="btn ghost" type="submit" disabled={!noticePassword}>{lib.noticeAction.label}</button>
          </form>
        {:else}
          <button class="btn ghost" onclick={() => lib.noticeAction?.run()}>{lib.noticeAction?.label}</button>
        {/if}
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
      <PlayTab {query} onInfo={openInfo} onBrowse={() => go("library")} />
    {:else if tab === "library"}
      <LibraryTab {query} {source} {storeNames} onInfo={openInfo} onStore={() => go("store")} />
    {:else if tab === "saves"}
      <SavesTab {query} {source} />
    {:else}
      <StoreTab {query} items={storeItems} />
    {/if}
    </div>
    {/key}
  </main>
</div>

{#if lib.picking}
  {@const picking = lib.picking}
  <PlayPicker game={picking} onConfirm={(option, name) => prepareGame(picking, option, name)} onClose={() => (lib.picking = null)} />
{:else if info && infoGame}
  <GameInfo
    game={infoGame}
    cover={info.cover}
    downloading={lib.progress[infoGame.id] !== undefined}
    onClose={() => (info = null)}
    onDownload={() => (askDownload(infoGame), (info = null))}
    onPlay={() => (playGame(infoGame), (info = null))}
    onDelete={() => (removeGame(infoGame), (info = null))}
  />
{:else}
  <HintBar
    hints={[
      { action: "confirm", label: "Select" },
      ...(tab === "play" || tab === "library" ? [{ action: "options" as const, label: "Info" }] : []),
      { action: "next", label: "Tabs" },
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
  header {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: 18px;
    margin-bottom: 26px;
  }
  .home :global(.mark) {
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
  .home,
  .tab {
    position: relative;
    z-index: 1;
    border: 0;
    background: transparent;
  }
  /* An opaque tile, like the app icon: dark with a green dot, or green when Play is open.
     The sliding highlight tucks in behind it. */
  .home {
    z-index: 2;
    padding: 8px;
    margin-right: 10px;
    border-radius: 14px;
    background: var(--surface);
    color: var(--text);
    transition: background-color 0.3s, color 0.3s, transform 0.2s;
  }
  .home:active {
    transform: scale(0.94);
  }
  .home.on {
    background: var(--accent);
    color: var(--accent-ink);
    --logo-dot: var(--text);
  }
  .tab {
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
    width: 240px;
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
  .notice-form {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .notice-form input {
    width: 160px;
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
  @media (max-width: 600px) {
    .shell {
      padding: 12px 14px 32px;
    }
    header {
      grid-template-columns: 1fr;
      gap: 12px;
    }
    .home :global(.mark) {
      height: 26px;
    }
    .search {
      flex: 1;
      width: auto;
    }
    .tab {
      padding: 8px 10px;
    }
  }
</style>
