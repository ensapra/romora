<script lang="ts">
  import ScrollRow from "$lib/ui/ScrollRow.svelte";
  import { tick } from "svelte";
  import ConsoleArt from "$lib/components/ConsoleArt.svelte";
  import FolderTile from "$lib/components/FolderTile.svelte";
  import FolderHead from "$lib/components/FolderHead.svelte";
  import AppTile from "$lib/components/AppTile.svelte";
  import StoreHero from "./StoreHero.svelte";
  import { controls } from "$lib/input/controls.svelte";
  import { focusSoon } from "$lib/input/focus";
  import { enterPlace } from "$lib/input/memory";
  import { prefs } from "$lib/state/prefs.svelte";
  import { api, inApp, type GameRef, type StoreItem } from "$lib/api/api";
  import { consoleName, consoleRank, inRomm } from "$lib/utils/consoles";
  import { installApp } from "$lib/state/installs.svelte";
  import { lib } from "$lib/state/state.svelte";
  import { platform } from "$lib/platform/platform.svelte";
  import { appSheet, nav, openApp } from "$lib/state/catalog.svelte";
  import AppRail from "$lib/components/AppRail.svelte";
  import { inStore, portsOf } from "$lib/utils/ports";
  import { featured as pickFeatured, gameKey, owns, rank, stackByGame, type GameStack, type Mine } from "$lib/utils/storeRank";
  import { PAGE, revealMore } from "$lib/utils/reveal";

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

  const consolesOf = (i: StoreItem) => (i.kind !== "emulator" ? [...new Set(i.games.map((g) => g.platform))] : i.systems);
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

  const featured = $derived(pickFeatured(ranked));
  const addedAt = (i: StoreItem) => (i.added ? Date.parse(i.added) : 0);
  const byPopularity = $derived([...items].sort((a, b) => (b.popularity ?? 0) - (a.popularity ?? 0)));
  /** Newest first, but only the relevant half, so new entries nobody plays don't fill the row. */
  const byNewest = $derived(ranked.slice(0, Math.ceil(ranked.length / 2)).map((r) => r.item).filter((i) => i.added).sort((a, b) => addedAt(b) - addedAt(a)));

  /** Ports of games the player has, most relevant first; with none, the most relevant ports. */
  const forYou = $derived.by(() => {
    const out: { item: StoreItem; console?: string }[] = [];
    for (const i of byRelevance) {
      if (i.kind === "emulator" || installed.has(i.id) || i.support?.install === false) continue;
      const g = i.games.find((g) => owns(mine, g));
      if (g) out.push({ item: i, console: g.platform });
    }
    if (out.length) return out;
    return byRelevance.filter((i) => i.kind !== "emulator" && !installed.has(i.id)).slice(0, 12).map((i) => ({ item: i }));
  });

  /** The best emulator for each console the player has games for (most games first), then
   * other well-rated ones; installed ones stay, marked, so the row shows what's covered. */
  const usefulEmulators = $derived.by(() => {
    const emus = byRelevance.filter((i) => i.kind === "emulator" && i.support?.install !== false);
    const consoles = [...mine.perConsole.entries()].sort((a, b) => b[1] - a[1]).map(([c]) => c);
    const out: { item: StoreItem; console?: string }[] = [];
    for (const c of consoles) {
      const best = emus.find((e) => e.systems.includes(c) && !out.some((o) => o.item.id === e.id));
      if (best) out.push({ item: best, console: c });
    }
    for (const e of emus) if (out.length < 12 && !out.some((o) => o.item.id === e.id)) out.push({ item: e });
    return out;
  });

  /** Every console RomM presents (see `inRomm`) with its ports and emulators (most relevant first); an emulator for several consoles is in each. */
  const consoles = $derived.by(() => {
    const by = new Map<string, { id: string; ports: StoreItem[]; emulators: StoreItem[]; have: number }>();
    const of = (id: string) => by.get(id) ?? by.set(id, { id, ports: [], emulators: [], have: 0 }).get(id)!;
    for (const i of byRelevance) {
      for (const c of consolesOf(i).filter(inRomm)) {
        const f = of(c);
        (i.kind === "emulator" ? f.emulators : f.ports).push(i);
        if (installed.has(i.id)) f.have++;
      }
    }
    return [...by.values()].sort((a, b) => consoleRank(a.id) - consoleRank(b.id) || name(a.id).localeCompare(name(b.id)));
  });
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

  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  function folderLine(c: (typeof consoles)[number]) {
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

{#snippet row(title: string, list: { item: StoreItem; console?: string }[])}
  {#if list.length}
    <section class="store-row" data-nav-section aria-label={title}>
      <h2 class="section-title">{title} <span class="count">{list.length}</span></h2>
      <ScrollRow label={title}>
        {#each list as x (x.item.id)}{@render tile(x.item, x.console, list.map((y) => y.item))}{/each}
      </ScrollRow>
    </section>
  {/if}
{/snippet}

<div data-nav-place={shownStack ? undefined : shownFolder ? "store:console" : q || game ? undefined : "store:consoles"} use:controls={{ anywhere: true, back }}>
{#if appSheet.id && appSheet.rail}
  <AppRail />
{:else if q || game}
  {#if game && !q && onBack}
    <FolderHead name={game.title} line={`${plural(results.length, "port")} · ${name(game.platform)}`} backLabel="Back" {onBack} />
  {/if}
  {#if results.length}
    {@const ports = results.filter((i) => i.kind !== "emulator")}
    {@const emulators = results.filter((i) => i.kind === "emulator")}
    {#if ports.length}
      <h2 class="section-title">Ports <span class="count">{ports.length}</span></h2>
      <div class="tile-grid">{#each ports.slice(0, shown) as i (i.id)}{@render tile(i, undefined, ports)}{/each}</div>
      {@render more(ports.length)}
    {/if}
    {#if emulators.length}
      <h2 class="section-title">Emulators <span class="count">{emulators.length}</span></h2>
      <div class="tile-grid square">{#each emulators as i (i.id)}{@render tile(i, undefined, emulators)}{/each}</div>
    {/if}
  {:else}
    <p class="muted none">Nothing matches “{query.trim()}”.</p>
  {/if}
{:else if shownFolder && shownStack}
  <FolderHead id={shownFolder.id} name={shownStack.title} line={`${plural(shownStack.ports.length, "port")} · ${name(shownFolder.id)}`} backLabel={`Back to ${name(shownFolder.id)}`} onBack={closeStack} />
  <div class="tile-grid">{#each shownStack.ports as i (i.id)}{@render tile(i, shownFolder.id, shownStack.ports)}{/each}</div>
{:else if shownFolder}
  <FolderHead id={shownFolder.id} name={name(shownFolder.id)} line={folderLine(shownFolder)} backLabel="Back to the Store" onBack={closeFolder} />
  {#if stacks.length}
    <h3 class="section-title">Ports <span class="count">{shownFolder.ports.length}</span></h3>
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
  {/if}
  {#if shownFolder.emulators.length}
    <h3 class="section-title">Emulators <span class="count">{shownFolder.emulators.length}</span></h3>
    <div class="tile-grid square">{#each shownFolder.emulators as i (i.id)}{@render tile(i, shownFolder.id, shownFolder.emulators)}{/each}</div>
  {/if}
{:else}
  {#each prefs.storeSections.filter((s) => s.on) as section (section.id)}
    {#if section.id === "featured"}
      <StoreHero slides={featured} {forLine} installed={(id) => installed.has(id)} canInstall={!installUnavailable} onOpen={(id) => openApp(id, undefined, featured.map((f) => f.item))} onInstall={installFromBanner} />
    {:else if section.id === "forYou"}
      {@render row("For you", forYou)}
    {:else if section.id === "emulators"}
      {@render row("Most useful emulators", usefulEmulators)}
    {:else if section.id === "popular"}
      {@render row("Popular", byPopularity.slice(0, 12).map((i) => ({ item: i })))}
    {:else if section.id === "new"}
      {@render row("Recently added", byNewest.slice(0, 12).map((i) => ({ item: i })))}
    {:else if section.id === "consoles"}
      <section class="store-row" data-nav-section aria-label="Consoles">
        <h2 class="section-title">Consoles <span class="count">{consoles.length}</span></h2>
        <div class="folder-grid">
          {#each consoles as c (c.id)}
            <FolderTile id={c.id} name={name(c.id)} sub={folderLine(c)} onclick={() => openFolder(c.id)}>
              {#snippet art()}<ConsoleArt id={c.id} />{/snippet}
            </FolderTile>
          {/each}
        </div>
      </section>
    {/if}
  {/each}
  {#if !prefs.storeSections.some((s) => s.on)}
    <p class="muted none">Every Store section is hidden. Turn some on in Settings › Store.</p>
  {/if}
{/if}
</div>

<style>
  .none {
    padding: 40px 0;
    text-align: center;
  }

  /* Side-scrolling rows of small tiles. */
  .store-row {
    margin-bottom: 30px;
  }
  .tile-grid + .section-title,
  .more-sentinel + .section-title {
    margin-top: 26px;
  }
  .more-sentinel {
    height: 1px;
  }

</style>
