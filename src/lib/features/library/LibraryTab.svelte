<script lang="ts">
  import GridSkeleton from "$lib/ui/GridSkeleton.svelte";
  import { centerSelected } from "$lib/utils/focusMotion";
  import type { Game, Installed, StoreItem } from "$lib/api/api";
  import GameGrid from "$lib/components/GameGrid.svelte";
  import FolderTile from "$lib/components/FolderTile.svelte";
  import FolderHead from "$lib/components/FolderHead.svelte";
  import ConsoleArt from "$lib/components/ConsoleArt.svelte";
  import AppTile from "$lib/components/AppTile.svelte";
  import { gameState } from "$lib/state/installs.svelte";
  import { lib } from "$lib/state/state.svelte";
  import { refresh, refreshAll } from "$lib/state/refresh.svelte";
  import { prefs } from "$lib/state/prefs.svelte";
  import { controls } from "$lib/input/controls.svelte";
  import { focusSoon } from "$lib/input/focus";
  import { enterPlace } from "$lib/input/memory";
  import { edgeFade } from "$lib/utils/edgeFade";
  import { appsMatching, byLastPlayed, byLetter, byState, byType, consoleFolders, matching, readyFirst, type GameSection } from "$lib/utils/libraryGroups";
  import { byRecentPlay } from "$lib/utils/order";
  import { tick } from "svelte";
  import { appSheet, catalogItem, nav, openApp } from "$lib/state/catalog.svelte";
  import AppRail from "$lib/components/AppRail.svelte";
  import { plural } from "$lib/utils/format";
  import Section from "$lib/ui/Section.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";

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

  let railOpen = false;
  $effect(() => {
    const opening = !railOpen;
    railOpen = !!focusId;
    if (focusId) void tick().then(() => centerSelected(opening));
  });
  // A game's options opened from search, or from another tab, sit beside its console's games,
  // never beside the console list (which doesn't fit a single column).
  $effect(() => {
    if (!focusId || prefs.libraryGroup !== "console" || view.console || query.trim()) return;
    const g = lib.games.find((x) => x.id === focusId);
    if (g) view.console = byConsole.folders.find((f) => f.games.some((x) => x.id === g.id))?.id ?? null;
  });

  const onDevice = $derived(lib.games.filter((g) => g.downloaded).length);
  const savesOnly = $derived(lib.games.filter((g) => g.save_only).length);
  const found = $derived(matching(lib.games, query));
  /** The console folder that's open. Leaving the tab closes it, so the Library opens on its consoles. */
  const view = $state({ console: null as string | null });
  // "More ports in the Store" counts what the Store lists, so hidden AI-built ones don't count.
  const byConsole = $derived(consoleFolders(lib.games, lib.apps, prefs.hideAi ? items.filter((i) => i.ai !== "generated") : items));
  const folder = $derived(prefs.libraryGroup === "console" ? byConsole.folders.find((f) => f.id === view.console) : undefined);

  /** Every grouping but Console: titled sections of the games matching the search. */
  const sections = $derived.by((): GameSection[] | undefined => {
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

  function openFolder(id: string) {
    view.console = id;
    void tick().then(() => (scrollTo({ top: 0 }), focusSoon("main [data-card]")));
  }
  function closeFolder() {
    view.console = null;
    void tick().then(() => enterPlace("library:consoles", "main [data-card]"));
  }

  function folderLine(f: (typeof byConsole.folders)[number]) {
    const ready = f.games.filter((g) => gameState(g) === "ready").length;
    const apps = f.ports.length + f.emulators.length;
    const saves = f.games.filter((g) => g.save_only).length;
    const roms = f.games.length - saves;
    return [roms || !saves ? plural(roms, "game") : "", ready ? `${ready} ready` : "", apps ? plural(apps, "app") : "", saves ? plural(saves, "save") : ""].filter(Boolean).join(" · ");
  }
  /** The catalog entry of an installed app. One the catalog no longer lists (an install from
   * before Addons, under its old id) still gets a tile, borrowing the picture and kind of the
   * entry with the same name, and opens a details window where it can be removed. */
  const squash = (t: string) => t.toLowerCase().replace(/[^a-z0-9]/g, "");
  const itemFor = (a: Installed): StoreItem => {
    const listed = catalogItem(a.id);
    if (listed) return listed;
    const name = storeNames[a.id] ?? a.id;
    const twin = items.find((i) => squash(i.name) === squash(name) || squash(i.id.split("--").pop() ?? "") === squash(a.id));
    return {
      id: a.id, name: twin?.name ?? name, kind: twin?.kind ?? "emulator", method: twin?.method, description: twin?.description ?? null,
      homepage: null, systems: twin?.systems ?? [], games: twin?.games ?? [], art: twin?.art, banner: twin?.banner, pictures: twin?.pictures,
    };
  };
  /** Installed apps matching the search, like the games around them. */
  const appsFound = (apps: Installed[]) => appsMatching(apps, query, (a) => itemFor(a).name);
  /** The Type grouping: ROMs, emulators, ports, then saves of games not in the library. */
  const typed = $derived(byType(found, gameState));
  const typedApps = $derived(appsFound(lib.apps).map((a) => ({ app: a, item: itemFor(a), sub: a.version })));
  const inUse = (f: (typeof byConsole.folders)[number]) => f.games.some((g) => g.downloaded) || f.ports.length > 0;
</script>

{#snippet appTiles(list: { app: Installed; item: StoreItem; sub: string }[])}
  {@const ports = list.filter((x) => x.item.kind !== "emulator")}
  {@const emulators = list.filter((x) => x.item.kind === "emulator")}
  {#if ports.length}
    <div class="tile-grid">{#each ports as x (x.app.id)}<AppTile item={x.item} sub={x.sub} onclick={() => openApp(x.app.id, x.item, ports.map((y) => y.item))} />{/each}</div>
  {/if}
  {#if emulators.length}
    <div class="tile-grid square">{#each emulators as x (x.app.id)}<AppTile item={x.item} sub={x.sub} onclick={() => openApp(x.app.id, x.item, emulators.map((y) => y.item))} />{/each}</div>
  {/if}
{/snippet}

{#snippet installedList(apps: Installed[], other = false)}
  <!-- Emulators and ports are always their own sections, in every grouping. -->
  {@const all = apps.map((a) => ({ app: a, item: itemFor(a), sub: a.version }))}
  {@const kinds = [
    { id: "emulators", title: other ? "Other emulators" : "Emulators", list: all.filter((x) => x.item.kind === "emulator") },
    { id: "ports", title: other ? "Other ports" : "Ports", list: all.filter((x) => x.item.kind !== "emulator") },
  ]}
  {#each kinds as k (k.id)}
    {#if k.list.length || !other}
      <Section title={k.title} count={k.list.length} class="focus-hide">
        {#snippet actions()}<button class="btn ghost compact-btn" onclick={onStore}>Store</button>{/snippet}
        {#if k.list.length === 0}
          <p class="card muted">{query.trim() ? `None match “${query}”.` : "None yet. Install them from the Store, or Romora will when a game needs one."}</p>
        {:else}
          {@render appTiles(k.list)}
        {/if}
      </Section>
    {/if}
  {/each}
{/snippet}

<div data-nav-place={folder ? undefined : "library:consoles"} use:controls={{ anywhere: true, back: folder && !focusId && !appSheet.id ? { label: "Consoles", run: closeFolder } : null }}>
{#if appSheet.id && appSheet.rail}
  <AppRail />
{:else if lib.error && !lib.games.length}
  <EmptyState error={lib.error}>
    <button class="btn" onclick={() => refreshAll()} disabled={refresh.running}>Try again</button>
  </EmptyState>
{:else if lib.loading && lib.games.length === 0}
  <GridSkeleton />
{:else if lib.games.length === 0}
  {@render installedList(lib.apps)}
  <EmptyState text={`No games found${source === "romm" ? " on your RomM server" : " in your folder"}.`} />
{:else if folder}
  <FolderHead class="focus-hide" id={folder.id} game={byRecentPlay(folder.games)[0]} name={folder.name} line={folderLine(folder)} backLabel="Back to consoles" onBack={closeFolder} />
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
  <Section title="Ports" count={folder.ports.length} class="focus-hide">
    {#if folder.ports.length}
      {@render appTiles(folder.ports.map((p) => ({ app: p.app, item: p.item, sub: p.title })))}
    {/if}
    {#if folder.morePorts}
      <button class="more" onclick={() => ((nav.storeConsole = folder!.id), onStore())}>{plural(folder.morePorts, "more port")} for {folder.name} in the Store</button>
    {/if}
  </Section>
  {/if}
  <Section title="Emulators" count={folder.emulators.length} class="focus-hide">
    {#if folder.emulators.length}
      {@render appTiles(folder.emulators.map((e) => ({ app: e.app, item: e.item, sub: e.app.version })))}
    {:else}
      {@const more = folder.moreEmulators}
      <!-- Say what the Store has, so "none installed" never reads as "none exists". -->
      <button class="more" onclick={() => ((nav.storeConsole = folder!.id), onStore())}>{more.length === 1 ? `${more[0].name} for ${folder.name} is in the Store, not installed yet. Romora gets it when a game needs it` : more.length ? `None installed yet. ${plural(more.length, "emulator")} for ${folder.name} in the Store; Romora gets one when a game needs it` : `No emulator for ${folder.name} in the Store yet`}</button>
    {/if}
  </Section>
{:else if prefs.libraryGroup === "console" && !query.trim()}
  <div class="folder-grid">
    {#each byConsole.folders as f (f.id)}
      <FolderTile id={f.id} name={f.name} sub={folderLine(f)} off={!inUse(f)} onclick={() => openFolder(f.id)}>
        {#snippet art()}<ConsoleArt id={f.id} game={byRecentPlay(f.games)[0]} />{/snippet}
      </FolderTile>
    {/each}
  </div>
  {#if byConsole.others.length}{@render installedList(byConsole.others, true)}{/if}
{:else if prefs.libraryGroup === "type"}
  <!-- ROMs, then emulators, then ports, then saves; a kind with nothing in it is left out. -->
  {#if typed.roms.length}
    <div class="home-collection library-collection" use:edgeFade>
      <GameGrid games={lib.games} {query} groups={[{ id: "roms", title: "ROMs", list: typed.roms }]} {onInfo} {focusId} />
    </div>
  {/if}
  {@const emulators = typedApps.filter((x) => x.item.kind === "emulator")}
  {@const ports = typedApps.filter((x) => x.item.kind !== "emulator")}
  {#if emulators.length}
    <Section title="Emulators" count={emulators.length} class="focus-hide">
      {@render appTiles(emulators)}
    </Section>
  {/if}
  {#if ports.length}
    <Section title="Ports" count={ports.length} class="focus-hide">
      {@render appTiles(ports)}
    </Section>
  {/if}
  {#if typed.saves.length}
    <div class="home-collection library-collection saves-only" use:edgeFade>
      <GameGrid games={lib.games} {query} groups={[{ id: "saves", title: "Saves", list: typed.saves }]} {onInfo} {focusId} />
    </div>
  {/if}
{:else}
  <div class="home-collection library-collection" use:edgeFade>
    <GameGrid games={lib.games} {query} groups={sections} {onInfo} {focusId} />
  </div>
  {@render installedList(appsFound(lib.apps))}
{/if}

{#if lib.games.length && !lib.error}
  <footer class="muted focus-hide">
    {lib.games.length - savesOnly} games{source === "romm" ? ` · ${onDevice} on this device` : ""}{savesOnly ? ` · ${plural(savesOnly, "save")} of games not in your library` : ""}
  </footer>
{/if}
</div>

<style>
  .card {
    margin: 0;
    font-size: var(--font-body-sm);
    background: var(--surface);
    border-radius: var(--radius);
    padding: 14px 16px;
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
    font-size: var(--font-small);
  }
  .more:hover,
  .more:focus-visible {
    color: var(--text);
    border-color: var(--accent);
  }
  .tile-grid + .more {
    margin-top: 12px;
  }
  footer {
    margin-top: 32px;
    font-size: var(--font-small);
    text-align: center;
  }
</style>
