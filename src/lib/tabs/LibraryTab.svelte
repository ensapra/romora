<script lang="ts" module>
  /** The console folder that's open; kept while switching tabs. */
  const view = $state({ console: null as string | null });
</script>

<script lang="ts">
  import GridSkeleton from "../GridSkeleton.svelte";
  import { centerSelected } from "../focusMotion";
  import type { Game, Installed, StoreItem } from "../api";
  import GameGrid from "../GameGrid.svelte";
  import FolderTile from "../FolderTile.svelte";
  import ConsoleArt from "../ConsoleArt.svelte";
  import RecompArt from "../RecompArt.svelte";
  import { gameState, lib, loadGames } from "../state.svelte";
  import { prefs } from "../prefs.svelte";
  import { focusFirst, onAction } from "../gamepad.svelte";
  import { edgeFade } from "../edgeFade";
  import { byLastPlayed, byLetter, byState, consoleFolders, matching, readyFirst, type Section } from "../libraryGroups";
  import { onMount, tick, type Snippet } from "svelte";

  let {
    query,
    source,
    storeNames,
    items,
    onInfo,
    onStore,
    focusId,
  }: {
    query: string;
    source: "romm" | "local";
    storeNames: Record<string, string>;
    /** The Store's catalog: which console each installed port or emulator belongs to. */
    items: StoreItem[];
    onInfo: (g: Game, cover: string | null) => void;
    onStore: () => void;
    /** The game whose options are open: the Library gathers into one column beside them. */
    focusId?: string;
  } = $props();

  $effect(() => {
    if (!focusId) return;
    void tick().then(centerSelected);
  });

  const onDevice = $derived(lib.games.filter((g) => g.downloaded).length);
  const found = $derived(matching(lib.games, query));
  const byConsole = $derived(consoleFolders(lib.games, lib.apps, items));
  const folder = $derived(prefs.libraryGroup === "console" ? byConsole.folders.find((f) => f.id === view.console) : undefined);

  /** Every grouping but Console: titled sections of the games matching the search. */
  const sections = $derived.by((): Section[] | undefined => {
    switch (prefs.libraryGroup) {
      case "state":
        return byState(found, gameState);
      case "letter":
        return byLetter(found);
      case "played":
        return byLastPlayed(found);
      case "console":
        // Searching across folders: the matches, under their console's name.
        return byConsole.folders
          .map((f) => ({ id: f.id, title: f.name, list: readyFirst(matching(f.games, query), gameState) }))
          .filter((s) => s.list.length);
      default:
        return undefined;
    }
  });
  const jumpLabels: Record<string, string> = { letter: "Letters", console: "Consoles" };
  const jumpLabel = $derived(jumpLabels[prefs.libraryGroup]);

  function openFolder(id: string) {
    view.console = id;
    void tick().then(() => (scrollTo({ top: 0 }), focusFirst()));
  }
  function closeFolder() {
    const id = view.console;
    view.console = null;
    void tick().then(() => document.querySelector<HTMLElement>(`main .folder[data-id="${CSS.escape(id ?? "")}"]`)?.focus());
  }
  onMount(() =>
    onAction((a) => {
      if (a === "back" && folder && !focusId) {
        closeFolder();
        return true;
      }
    }),
  );

  const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  function folderLine(f: (typeof byConsole.folders)[number]) {
    const ready = f.games.filter((g) => gameState(g) === "ready").length;
    const apps = f.ports.length + f.emulators.length;
    return [plural(f.games.length, "game"), ready ? `${ready} ready` : "", apps ? plural(apps, "app") : ""].filter(Boolean).join(" · ");
  }
  const inUse = (f: (typeof byConsole.folders)[number]) => f.games.some((g) => g.downloaded) || f.ports.length > 0;
</script>

{#snippet appCard(app: Installed, name: string, kind: string, art: Snippet)}
  <div class="app-card">
    <span class="thumb">{@render art()}</span>
    <span class="app-text"><strong>{name}</strong><span class="muted">{kind} · {app.version}</span></span>
  </div>
{/snippet}

{#snippet installedList(apps: Installed[], title: string)}
  <section class="apps focus-hide">
    <div class="apps-head">
      <h3 class="section-title">{title} <span class="count">{apps.length}</span></h3>
      <button class="btn ghost small" onclick={onStore}>Store</button>
    </div>
    <div class="apps-card">
      {#if apps.length === 0}
        <p class="muted">None yet. Install them from the Store, or Romora will when a game needs one.</p>
      {:else}
        <div class="app-row">
          {#each apps as a (a.id)}
            <span class="app"><strong>{storeNames[a.id] ?? a.id}</strong><span class="muted">{a.version}</span></span>
          {/each}
        </div>
      {/if}
    </div>
  </section>
{/snippet}

{#if lib.error}
  <div class="empty">
    <p class="error">{lib.error}</p>
    <button class="btn" onclick={() => loadGames(true)}>Try again</button>
  </div>
{:else if lib.loading && lib.games.length === 0}
  <GridSkeleton />
{:else if lib.games.length === 0}
  {@render installedList(lib.apps, "Installed ports and emulators")}
  <div class="empty">
    <p class="muted">No games found{source === "romm" ? " on your RomM server" : " in your folder"}.</p>
  </div>
{:else if folder}
  <header class="folder-head focus-hide">
    <button class="btn ghost back" onclick={closeFolder} aria-label="Back to consoles">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
    </button>
    <span class="head-art"><ConsoleArt id={folder.id} /></span>
    <div>
      <h2>{folder.name}</h2>
      <p class="muted">{folderLine(folder)}</p>
    </div>
  </header>
  <div class="home-collection library-collection" use:edgeFade>
    <GameGrid
      games={folder.games}
      {query}
      groups={[{ id: "games", title: "Games", list: readyFirst(matching(folder.games, query), gameState) }]}
      {onInfo}
      {focusId}
    />
  </div>
  {#if folder.ports.length || folder.morePorts}
  <section class="apps focus-hide" aria-label="Ports">
    <div class="apps-head"><h3 class="section-title">Ports <span class="count">{folder.ports.length}</span></h3></div>
    {#if folder.ports.length}
      <div class="app-grid">
        {#each folder.ports as p (p.app.id)}
          {#snippet art()}<RecompArt title={p.title} platform={folder.id} console={folder.name} label="Port" />{/snippet}
          {@render appCard(p.app, p.item.name, p.title, art)}
        {/each}
      </div>
    {/if}
    {#if folder.morePorts}
      <button class="more" onclick={onStore}>{plural(folder.morePorts, "more port")} for {folder.name} in the Store</button>
    {/if}
  </section>
  {/if}
  <section class="apps focus-hide" aria-label="Emulators">
    <div class="apps-head"><h3 class="section-title">Emulators <span class="count">{folder.emulators.length}</span></h3></div>
    {#if folder.emulators.length}
      <div class="app-grid">
        {#each folder.emulators as e (e.app.id)}
          {#snippet art()}<span class="badge">{e.item.name.slice(0, 1)}</span>{/snippet}
          {@render appCard(e.app, e.item.name, "Emulator", art)}
        {/each}
      </div>
    {:else}
      <button class="more" onclick={onStore}>No emulator installed. Romora gets one when a game needs it, or pick one in the Store</button>
    {/if}
  </section>
{:else if prefs.libraryGroup === "console" && !query.trim()}
  <div class="folder-grid" style="--per-row: {prefs.perRow}">
    {#each byConsole.folders as f (f.id)}
      <FolderTile id={f.id} name={f.name} sub={folderLine(f)} off={!inUse(f)} onclick={() => openFolder(f.id)}>
        {#snippet art()}<ConsoleArt id={f.id} />{/snippet}
      </FolderTile>
    {/each}
  </div>
  {#if byConsole.others.length}{@render installedList(byConsole.others, "Other ports and emulators")}{/if}
{:else}
  <div class="home-collection library-collection" use:edgeFade>
    <GameGrid games={lib.games} {query} groups={sections} jump={jumpLabel} {onInfo} {focusId} />
  </div>
  {@render installedList(lib.apps, "Installed ports and emulators")}
{/if}

{#if lib.games.length && !lib.error}
  <footer class="muted focus-hide">
    {lib.games.length} games{source === "romm" ? ` · ${onDevice} on this device` : ""}
  </footer>
{/if}

<style>
  .apps {
    margin-top: 34px;
  }
  .apps-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    min-height: 34px;
    margin-bottom: 8px;
  }
  h3 {
    margin: 0;
  }
  .apps-card {
    background: var(--surface);
    border-radius: var(--radius);
    padding: 14px 16px;
  }
  .small {
    padding: 6px 10px;
    font-size: 0.85rem;
  }
  .apps p {
    margin: 0;
    font-size: 0.9rem;
  }
  .app-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .app {
    display: inline-flex;
    gap: 8px;
    align-items: baseline;
    background: var(--surface-2);
    border-radius: 999px;
    padding: 6px 12px;
    font-size: 0.88rem;
  }
  .app .muted {
    font-size: 0.78rem;
  }
  .folder-head {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-bottom: 22px;
  }
  .folder-head h2 {
    margin: 0;
    font-size: 1.3rem;
  }
  .folder-head p {
    margin: 2px 0 0;
    font-size: 0.85rem;
  }
  .back {
    width: 40px;
    height: 40px;
    padding: 0;
    display: grid;
    place-items: center;
  }
  .back svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .head-art {
    position: relative;
    width: 72px;
    aspect-ratio: 4 / 3;
    border-radius: 10px;
    overflow: hidden;
    flex: none;
  }
  .app-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 12px;
  }
  .app-card {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    background: var(--surface);
    border-radius: var(--radius);
    padding: 10px;
  }
  .thumb {
    position: relative;
    flex: none;
    width: 64px;
    aspect-ratio: 4 / 3;
    border-radius: 8px;
    overflow: hidden;
    display: grid;
    place-items: center;
    background: var(--surface-2);
  }
  .badge {
    font-weight: 700;
    font-size: 1.1rem;
    color: #7aa7ff;
  }
  .app-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .app-text > * {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .app-text .muted {
    font-size: 0.8rem;
  }
  .more {
    margin-top: 10px;
    border: 1px dashed var(--line);
    background: transparent;
    border-radius: var(--radius);
    padding: 12px 14px;
    width: 100%;
    text-align: left;
    color: var(--muted);
    font-size: 0.88rem;
  }
  .more:hover,
  .more:focus-visible {
    color: var(--text);
    border-color: var(--accent);
    outline: none;
  }
  .app-grid + .more {
    margin-top: 12px;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    padding: 80px 0;
  }
  footer {
    margin-top: 32px;
    font-size: 0.85rem;
    text-align: center;
  }
</style>
