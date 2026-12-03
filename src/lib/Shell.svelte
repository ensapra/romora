<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Game, type SetupState, type StoreItem } from "./api";
  import logo from "./assets/logo.svg";
  import GameInfo from "./GameInfo.svelte";
  import Glyph from "./Glyph.svelte";
  import HintBar from "./HintBar.svelte";
  import { focusFirst, onAction, pad } from "./gamepad.svelte";
  import { downloadGame, lib, listen, loadApps, loadGames, removeGame } from "./state.svelte";
  import PlayTab from "./tabs/PlayTab.svelte";
  import LibraryTab from "./tabs/LibraryTab.svelte";
  import SavesTab from "./tabs/SavesTab.svelte";
  import StoreTab from "./tabs/StoreTab.svelte";

  let { setup, onOpenSettings }: { setup: SetupState; onOpenSettings: () => void } = $props();

  const tabs = [
    { id: "play", label: "Play" },
    { id: "library", label: "Library" },
    { id: "saves", label: "Saves" },
    { id: "store", label: "Store" },
  ] as const;
  type Tab = (typeof tabs)[number]["id"];

  let tab = $state<Tab>("play");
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
    });
  });

  const placeholder = $derived(
    { play: "Search ready games", library: "Search your library", saves: "Search saves", store: "Search recomps and emulators" }[tab],
  );
</script>

<div class="shell">
  <header>
    <img class="mark" src={logo} alt="Romora" />
    <nav class="tabs" aria-label="Sections">
      {#if pad.active}<Glyph action="prev" />{/if}
      {#each tabs as t (t.id)}
        <button class="tab" class:on={tab === t.id} aria-current={tab === t.id ? "page" : undefined} onclick={() => go(t.id)}>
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
      <button class="btn ghost" onclick={() => (lib.notice = "")}>Dismiss</button>
    </div>
  {/if}

  <main class:padded={pad.active}>
    {#if tab === "play"}
      <PlayTab {query} onInfo={openInfo} onBrowse={() => go("library")} />
    {:else if tab === "library"}
      <LibraryTab {query} {source} {storeNames} onInfo={openInfo} onStore={() => go("store")} />
    {:else if tab === "saves"}
      <SavesTab {query} {source} />
    {:else}
      <StoreTab {query} items={storeItems} />
    {/if}
  </main>
</div>

{#if info && infoGame}
  <GameInfo
    game={infoGame}
    cover={info.cover}
    downloading={lib.progress[infoGame.id] !== undefined}
    onClose={() => (info = null)}
    onDownload={() => (downloadGame(infoGame), (info = null))}
    onDelete={() => (removeGame(infoGame), (info = null))}
  />
{:else}
  <HintBar
    hints={[
      { action: "confirm", label: "Select" },
      ...(tab === "play" || tab === "library" ? [{ action: "options" as const, label: "Info" }] : []),
      { action: "next", label: "Tabs" },
      { action: "menu", label: "Settings" },
    ]}
  />
{/if}

<style>
  .shell {
    max-width: 1320px;
    margin: 0 auto;
    padding: 20px 28px 40px;
  }
  header {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 18px;
    margin-bottom: 26px;
  }
  .mark {
    height: 30px;
  }
  .tabs {
    display: flex;
    align-items: center;
    gap: 4px;
    justify-self: center;
    padding: 4px;
    background: var(--surface);
    border-radius: 999px;
  }
  .tabs :global(.pill),
  .tabs :global(.glyph) {
    margin: 0 6px;
  }
  .tab {
    border: 0;
    background: transparent;
    border-radius: 999px;
    padding: 8px 18px;
    font-weight: 600;
    color: var(--muted);
    transition: background 0.15s, color 0.15s;
  }
  .tab:hover {
    color: var(--text);
  }
  .tab.on {
    background: var(--text);
    color: var(--bg);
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
  .padded {
    padding-bottom: 56px;
  }
  @media (max-width: 980px) {
    header {
      grid-template-columns: auto 1fr;
    }
    .tabs {
      grid-row: 2;
      grid-column: 1 / -1;
      justify-self: stretch;
      justify-content: space-between;
    }
    .tools {
      justify-self: end;
    }
  }
  @media (max-width: 600px) {
    .shell {
      padding: 12px 14px 32px;
    }
    header {
      gap: 12px;
    }
    .mark {
      height: 26px;
    }
    .search {
      width: 100%;
    }
    .tools {
      justify-self: stretch;
    }
    .tab {
      padding: 8px 12px;
      flex: 1;
    }
  }
</style>
