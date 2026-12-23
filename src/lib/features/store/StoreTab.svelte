<script lang="ts">
  import ScrollRow from "$lib/ui/ScrollRow.svelte";
  import { tick } from "svelte";
  import ConsoleArt from "$lib/components/ConsoleArt.svelte";
  import FolderTile from "$lib/components/FolderTile.svelte";
  import FolderHead from "$lib/components/FolderHead.svelte";
  import AppTile from "$lib/components/AppTile.svelte";
  import StoreHero from "./StoreHero.svelte";
  import { byConsole, consolesOf, forYou, newest, popular, usefulEmulators, type ConsoleShelf, type Shelved } from "./shelves";
  import { controls } from "$lib/input/controls.svelte";
  import { focusSoon } from "$lib/input/focus";
  import { enterPlace } from "$lib/input/memory";
  import { prefs } from "$lib/state/prefs.svelte";
  import { api, inApp, type GameRef, type StoreItem } from "$lib/api/api";
  import { consoleName } from "$lib/utils/consoles";
  import { installApp } from "$lib/state/installs.svelte";
  import { lib } from "$lib/state/state.svelte";
  import { platform } from "$lib/platform/platform.svelte";
  import { appSheet, catalogLoad, loadCatalog, nav, openApp } from "$lib/state/catalog.svelte";
  import AppRail from "$lib/components/AppRail.svelte";
  import { inStore, portsOf } from "$lib/utils/ports";
  import { featured as pickFeatured, gameKey, rank, stackByGame, type GameStack, type Mine } from "$lib/utils/storeRank";
  import { PAGE, revealMore } from "$lib/utils/reveal";
  import { plural } from "$lib/utils/format";
  import GridSkeleton from "$lib/ui/GridSkeleton.svelte";
  import Section from "$lib/ui/Section.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";

  let {
    query,
    game = null,
    items: all,
    onBack,
  }: {
    query: string;
    /** Shows every port of exactly this game (a port's "every port of this game" link). */
    game?: GameRef | null;
    items: StoreItem[];
    /** Back to the port that opened this list. */
    onBack?: () => void;
  } = $props();

  /** The console folder that is open, like the Library's, and the game whose ports are open in it. */
  let folder = $state<string | null>(null);
  let stackKey = $state<string | null>(null);
  /** Tiles shown in the open grid; more come as the player scrolls. */
  let shown = $state(PAGE);

  const name = (slug: string) => consoleName(slug);

  const installed = $derived(new Map(lib.apps.map((a) => [a.id, a])));
  /** Only what this device can have (a build Romora installs, or installed), minus hidden AI-built ones. */
  const items = $derived(all.filter((i) => inStore(i, installed.has(i.id), prefs.hideAi)));

  const q = $derived(query.trim().toLowerCase());
  /** What each entry is searched by, worked out once per catalog rather than on every key press. */
  const haystacks = $derived(
    new Map(items.map((i) => [i.id, (i.name + " " + (i.aliases ?? []).join(" ") + " " + i.games.map((g) => g.title).join(" ") + " " + consolesOf(i).map(name).join(" ")).toLowerCase()])),
  );

  const installUnavailable = $derived(inApp && !platform.info.capabilities.managed_app_installation);

  const mine = $derived.by((): Mine => {
    const perConsole = new Map<string, number>();
    for (const g of lib.games) perConsole.set(g.platform, (perConsole.get(g.platform) ?? 0) + 1);
    const igdb = new Set(lib.games.filter((g) => g.igdb != null).map((g) => `${g.platform}|${g.igdb}`));
    return { games: new Set(lib.games.map((g) => gameKey(g.platform, g.name))), igdb, perConsole };
  });
  /** Every entry, most relevant first: what every list below is ordered by. */
  const ranked = $derived(rank(items, mine));
  const byRelevance = $derived(ranked.map((r) => r.item));
  const results = $derived(q ? byRelevance.filter((i) => haystacks.get(i.id)?.includes(q)) : game ? portsOf(byRelevance, game) : []);

  const have = (i: StoreItem) => installed.has(i.id);
  const featured = $derived(pickFeatured(ranked));
  const consoles = $derived(byConsole(byRelevance, have));
  const shownFolder = $derived(folder && !q ? consoles.find((c) => c.id === folder) : undefined);
  // A console's ports are listed A to Z by the name each tile shows (Pau, 2026-12-09): a port's
  // own name, or the game's for a stack of several ports of one game. Inside a stack too.
  const byName = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: "base", numeric: true });
  const stackLabel = (s: GameStack) => (s.ports.length > 1 ? s.title : s.ports[0].name);
  const stacks = $derived(
    shownFolder
      ? stackByGame(shownFolder.ports, shownFolder.id)
          .map((s) => ({ ...s, ports: [...s.ports].sort((a, b) => byName(a.name, b.name)) }))
          .sort((a, b) => byName(stackLabel(a), stackLabel(b)))
      : [],
  );
  const shownStack = $derived(stackKey ? stacks.find((s) => s.key === stackKey) : undefined);

  // The Library's "more ports in the Store" opens its console here.
  $effect(() => {
    const id = nav.storeConsole;
    if (!id) return;
    nav.storeConsole = null;
    openFolder(id);
  });
  function openFolder(id: string) {
    folder = id;
    stackKey = null;
    void tick().then(() => (scrollTo({ top: 0 }), focusSoon("main [data-card]")));
  }
  function closeFolder() {
    folder = null;
    stackKey = null;
    void tick().then(() => enterPlace("store:consoles", "main [data-card]"));
  }
  function openStack(s: GameStack) {
    stackKey = s.key;
    void tick().then(() => (scrollTo({ top: 0 }), focusSoon("main [data-card]")));
  }
  function closeStack() {
    stackKey = null;
    void tick().then(() => enterPlace("store:console", "main [data-card]"));
  }
  // A new search or folder starts from the first page again.
  $effect(() => {
    void q;
    void folder;
    shown = PAGE;
  });

  /** What Back leaves, innermost first. */
  const back = $derived(
    appSheet.id ? null
      : shownStack ? { label: name(shownFolder!.id), run: closeStack }
      : shownFolder ? { label: "Store", run: closeFolder }
      : onBack ? { label: "Back", run: onBack }
      : null,
  );

  function folderLine(c: ConsoleShelf) {
    const parts = [];
    if (c.ports.length) parts.push(plural(c.ports.length, "port"));
    if (c.emulators.length) parts.push(plural(c.emulators.length, "emulator"));
    if (c.have) parts.push(`${c.have} installed`);
    return parts.join(" · ");
  }

  function forLine(i: StoreItem) {
    if (i.kind !== "emulator") return i.games.map((g) => `${g.title} (${name(g.platform)})`).join(", ");
    return i.systems.map(name).join(" · ");
  }

  /** Banner download: straight away, unless there is no file for this device; then the details say why. */
  async function installFromBanner(i: StoreItem) {
    const d = await api.resolveDownload(i.id).catch(() => null);
    if (!d) openApp(i.id);
    else await installApp(i.id, i.name);
  }
</script>

{#snippet tile(i: StoreItem, inConsole?: string, list?: StoreItem[])}
  <!-- An emulator always says which consoles it plays; a port, its game. Opening one keeps the
       list it is in beside the details, like an opened game. -->
  <AppTile item={i} console={inConsole} sub={i.kind === "emulator" ? i.systems.map(name).join(", ") : ""} installed={installed.has(i.id)} onclick={() => openApp(i.id, undefined, list)} />
{/snippet}

{#snippet more(total: number)}
  {#if total > shown}<div class="more-sentinel" use:revealMore={() => (shown += PAGE)} aria-hidden="true"></div>{/if}
{/snippet}

{#snippet row(title: string, list: Shelved[])}
  {#if list.length}
    <Section {title} count={list.length} level={2} class="store-row">
      <ScrollRow label={title}>
        {#each list as x (x.item.id)}{@render tile(x.item, x.console, list.map((y) => y.item))}{/each}
      </ScrollRow>
    </Section>
  {/if}
{/snippet}

<div data-nav-place={shownStack ? undefined : shownFolder ? "store:console" : q || game ? undefined : "store:consoles"} use:controls={{ anywhere: true, back }}>
{#if appSheet.id && appSheet.rail}
  <AppRail />
{:else if !all.length && !catalogLoad.done}
  <GridSkeleton />
{:else if !all.length && catalogLoad.error}
  <EmptyState title="The Store couldn't be read" error={catalogLoad.error}>
    <button class="btn" onclick={loadCatalog}>Try again</button>
  </EmptyState>
{:else if q || game}
  {#if game && !q && onBack}
    <FolderHead name={game.title} line={`${plural(results.length, "port")} · ${name(game.platform)}`} backLabel="Back" {onBack} />
  {/if}
  {#if results.length}
    {@const ports = results.filter((i) => i.kind !== "emulator")}
    {@const emulators = results.filter((i) => i.kind === "emulator")}
    {#if ports.length}
      <Section title="Ports" count={ports.length} level={2}>
      <div class="tile-grid">{#each ports.slice(0, shown) as i (i.id)}{@render tile(i, undefined, ports)}{/each}</div>
      {@render more(ports.length)}
      </Section>
    {/if}
    {#if emulators.length}
      <Section title="Emulators" count={emulators.length} level={2}>
      <div class="tile-grid square">{#each emulators as i (i.id)}{@render tile(i, undefined, emulators)}{/each}</div>
      </Section>
    {/if}
  {:else}
    <EmptyState text="Nothing matches “{query.trim()}”." />
  {/if}
{:else if shownFolder && shownStack}
  <FolderHead id={shownFolder.id} name={shownStack.title} line={`${plural(shownStack.ports.length, "port")} · ${name(shownFolder.id)}`} backLabel={`Back to ${name(shownFolder.id)}`} onBack={closeStack} />
  <div class="tile-grid">{#each shownStack.ports as i (i.id)}{@render tile(i, shownFolder.id, shownStack.ports)}{/each}</div>
{:else if shownFolder}
  <FolderHead id={shownFolder.id} name={name(shownFolder.id)} line={folderLine(shownFolder)} backLabel="Back to the Store" onBack={closeFolder} />
  {#if stacks.length}
    <Section title="Ports" count={shownFolder.ports.length}>
    <div class="tile-grid">
      {#each stacks.slice(0, shown) as st (st.key)}
        {#if st.ports.length === 1}
          {@render tile(st.ports[0], shownFolder.id, stacks.map((x) => x.ports[0]))}
        {:else}
          <!-- Several ports of one game: one stack, opened to pick. -->
          <AppTile item={st.ports[0]} console={shownFolder.id} title={st.title} stack={st.ports.length} installed={st.ports.some((p) => installed.has(p.id))} onclick={() => openStack(st)} />
        {/if}
      {/each}
    </div>
    {@render more(stacks.length)}
    </Section>
  {/if}
  {#if shownFolder.emulators.length}
    <Section title="Emulators" count={shownFolder.emulators.length}>
    <div class="tile-grid square">{#each shownFolder.emulators as i (i.id)}{@render tile(i, shownFolder.id, shownFolder.emulators)}{/each}</div>
    </Section>
  {/if}
{:else}
  {#each prefs.storeSections.filter((s) => s.on) as section (section.id)}
    {#if section.id === "featured"}
      <StoreHero slides={featured} {forLine} installed={(id) => installed.has(id)} canInstall={!installUnavailable} onOpen={(id) => openApp(id, undefined, featured.map((f) => f.item))} onInstall={installFromBanner} />
    {:else if section.id === "forYou"}
      {@render row("For you", forYou(byRelevance, mine, have))}
    {:else if section.id === "emulators"}
      {@render row("Most useful emulators", usefulEmulators(byRelevance, mine))}
    {:else if section.id === "popular"}
      {@render row("Popular", popular(items))}
    {:else if section.id === "new"}
      {@render row("Recently added", newest(ranked))}
    {:else if section.id === "consoles"}
      <Section title="Consoles" count={consoles.length} level={2} class="store-row">
        <div class="folder-grid">
          {#each consoles as c (c.id)}
            <FolderTile id={c.id} name={name(c.id)} sub={folderLine(c)} onclick={() => openFolder(c.id)}>
              {#snippet art()}<ConsoleArt id={c.id} />{/snippet}
            </FolderTile>
          {/each}
        </div>
      </Section>
    {/if}
  {/each}
  {#if !prefs.storeSections.some((s) => s.on)}
    <EmptyState text="Every Store section is hidden. Turn some on in Settings › Store." />
  {/if}
{/if}
</div>

<style>
  .more-sentinel { height: 1px; }
</style>
