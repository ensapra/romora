<script lang="ts">
  import ScrollRow from "../ScrollRow.svelte";
  import { onMount } from "svelte";
  import ConsoleArt from "../ConsoleArt.svelte";
  import FolderTile from "../FolderTile.svelte";
  import AppInfo from "../AppInfo.svelte";
  import AppTile from "../AppTile.svelte";
  import StoreHero from "../StoreHero.svelte";
  import { focusFirst, onAction } from "../gamepad.svelte";
  import { prefs } from "../prefs.svelte";
  import { api, inApp, type StoreItem } from "../api";
  import { consoleName, consoleRank } from "../consoles";
  import { installApp, lib } from "../state.svelte";
  import { platform } from "../platform.svelte";

  let { query, items }: { query: string; items: StoreItem[] } = $props();

  /** The console folder that is open, like the Library's. */
  let folder = $state<string | null>(null);
  /** The item whose details sheet is open. */
  let sheet = $state<string | null>(null);

  const name = consoleName;
  const rank = consoleRank;
  const norm = (t: string) => t.toLowerCase().replace(/[^a-z0-9]/g, "");

  const consolesOf = (i: StoreItem) => (i.kind !== "emulator" ? [...new Set(i.games.map((g) => g.platform))] : i.systems);
  const q = $derived(query.trim().toLowerCase());
  const matches = (i: StoreItem) =>
    (i.name + " " + (i.aliases ?? []).join(" ") + " " + i.games.map((g) => g.title).join(" ") + " " + consolesOf(i).map(name).join(" "))
      .toLowerCase()
      .includes(q);
  const results = $derived(q ? items.filter(matches) : []);

  const installed = $derived(new Map(lib.apps.map((a) => [a.id, a])));
  const installUnavailable = $derived(inApp && !platform.info.capabilities.managed_app_installation);
  const popularity = (i: StoreItem) => i.popularity ?? 0;
  const addedAt = (i: StoreItem) => (i.added ? Date.parse(i.added) : 0);
  const byPopularity = $derived([...items].sort((a, b) => popularity(b) - popularity(a)));
  const byNewest = $derived([...items].filter((i) => i.added).sort((a, b) => addedAt(b) - addedAt(a)));

  /** The banner: the newest few (last 30 days) and the most popular, taking turns. */
  const featured = $derived.by(() => {
    const month = Date.now() - 30 * 86_400_000;
    const fresh = byNewest.filter((i) => addedAt(i) >= month).slice(0, 3);
    const hot = byPopularity.filter((i) => !fresh.includes(i)).slice(0, 3);
    const out: { item: StoreItem; tag: "New" | "Trending" }[] = [];
    for (let n = 0; n < Math.max(fresh.length, hot.length); n++) {
      if (fresh[n]) out.push({ item: fresh[n], tag: "New" });
      if (hot[n]) out.push({ item: hot[n], tag: "Trending" });
    }
    return out;
  });

  /** Ports of games the player has, and emulators for consoles they have games for but nothing to play them with. */
  const forYou = $derived.by(() => {
    const mine = new Set(lib.games.map((g) => `${g.platform}|${norm(g.name)}`));
    const perConsole = new Map<string, number>();
    for (const g of lib.games) perConsole.set(g.platform, (perConsole.get(g.platform) ?? 0) + 1);
    const covered = new Set(items.filter((i) => i.kind === "emulator" && installed.has(i.id)).flatMap((i) => i.systems));
    const out: { item: StoreItem; why: string; console?: string }[] = [];
    for (const i of byPopularity) {
      if (installed.has(i.id)) continue;
      if (i.kind !== "emulator") {
        const g = i.games.find((g) => mine.has(`${g.platform}|${norm(g.title)}`));
        if (g) out.push({ item: i, why: `You have ${g.title}`, console: g.platform });
      } else {
        const c = i.systems.find((s) => perConsole.has(s) && !covered.has(s));
        if (c && !out.some((o) => o.item.kind === "emulator" && o.console === c)) {
          const n = perConsole.get(c)!;
          out.push({ item: i, why: `For your ${n} ${name(c)} game${n === 1 ? "" : "s"}`, console: c });
        }
      }
    }
    return out;
  });

  /** Every console with its ports and emulators; an emulator for several consoles is in each. */
  const consoles = $derived(
    [...new Set(items.flatMap(consolesOf))]
      .sort((a, b) => rank(a) - rank(b))
      .map((id) => {
        const ports = items.filter((i) => i.kind !== "emulator" && i.games.some((g) => g.platform === id));
        const emulators = items.filter((i) => i.kind === "emulator" && i.systems.includes(id));
        const have = [...ports, ...emulators].filter((i) => installed.has(i.id)).length;
        return { id, ports, emulators, have };
      }),
  );
  const shownFolder = $derived(folder && !q ? consoles.find((c) => c.id === folder) : undefined);
  const shownItem = $derived(sheet ? items.find((i) => i.id === sheet) : undefined);

  function openSheet(id: string) {
    sheet = id;
    queueMicrotask(() => focusFirst());
  }
  function closeSheet() {
    const id = sheet;
    sheet = null;
    queueMicrotask(() => document.querySelector<HTMLElement>(`[data-item="${CSS.escape(id ?? "")}"]`)?.focus());
  }
  function openFolder(id: string) {
    folder = id;
    queueMicrotask(() => focusFirst());
  }
  function closeFolder() {
    const id = folder;
    folder = null;
    queueMicrotask(() => document.querySelector<HTMLElement>(`.folder[data-id="${CSS.escape(id ?? "")}"]`)?.focus());
  }

  onMount(() =>
    onAction((a) => {
      if (a !== "back") return;
      if (sheet) {
        closeSheet();
        return true;
      }
      if (folder) {
        closeFolder();
        return true;
      }
    }),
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

  /** Banner download: straight away, unless VirusTotal flags the file; then the details say why. */
  async function installFromBanner(i: StoreItem) {
    const d = await api.resolveDownload(i.id).catch(() => null);
    if (d?.scan.status === "flagged") openSheet(i.id);
    else await installApp(i.id, i.name);
  }
</script>

{#snippet tile(i: StoreItem, why: string, inConsole?: string)}
  <!-- An emulator always says which consoles it plays. -->
  <AppTile item={i} console={inConsole} sub={i.kind === "emulator" ? i.systems.map(name).join(", ") : why} installed={installed.has(i.id)} onclick={() => openSheet(i.id)} />
{/snippet}

{#snippet row(title: string, list: { item: StoreItem; why: string; console?: string }[])}
  {#if list.length}
    <section class="store-row" aria-label={title}>
      <h2 class="section-title">{title} <span class="count">{list.length}</span></h2>
      <ScrollRow label={title}>
        {#each list as x (x.item.id)}{@render tile(x.item, title === "For you" ? "" : x.why, x.console)}{/each}
      </ScrollRow>
    </section>
  {/if}
{/snippet}

{#if q}
  {#if results.length}
    {@const ports = results.filter((i) => i.kind !== "emulator")}
    {@const emulators = results.filter((i) => i.kind === "emulator")}
    {#if ports.length}
      <h2 class="section-title">Ports <span class="count">{ports.length}</span></h2>
      <div class="tile-grid">{#each ports as i (i.id)}{@render tile(i, i.games.map((g) => g.title).join(", "))}{/each}</div>
    {/if}
    {#if emulators.length}
      <h2 class="section-title">Emulators <span class="count">{emulators.length}</span></h2>
      <div class="tile-grid square">{#each emulators as i (i.id)}{@render tile(i, "")}{/each}</div>
    {/if}
  {:else}
    <p class="muted none">Nothing matches “{query.trim()}”.</p>
  {/if}
{:else if shownFolder}
  <header class="folder-head">
    <button class="btn ghost back" onclick={closeFolder} aria-label="Back to the Store">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
    </button>
    <span class="head-art"><ConsoleArt id={shownFolder.id} /></span>
    <div>
      <h2>{name(shownFolder.id)}</h2>
      <p class="muted">{folderLine(shownFolder)}</p>
    </div>
  </header>
  {#if shownFolder.ports.length}
    <h3 class="section-title">Ports <span class="count">{shownFolder.ports.length}</span></h3>
    <div class="tile-grid">{#each shownFolder.ports as i (i.id)}{@render tile(i, i.games.map((g) => g.title).join(", "), shownFolder.id)}{/each}</div>
  {/if}
  {#if shownFolder.emulators.length}
    <h3 class="section-title">Emulators <span class="count">{shownFolder.emulators.length}</span></h3>
    <div class="tile-grid square">{#each shownFolder.emulators as i (i.id)}{@render tile(i, "", shownFolder.id)}{/each}</div>
  {/if}
{:else}
  {#each prefs.storeSections.filter((s) => s.on) as section (section.id)}
    {#if section.id === "featured"}
      <StoreHero slides={featured} {forLine} installed={(id) => installed.has(id)} canInstall={!installUnavailable} onOpen={openSheet} onInstall={installFromBanner} />
    {:else if section.id === "forYou"}
      {@render row(
        "For you",
        forYou.length ? forYou : byPopularity.filter((i) => !installed.has(i.id)).slice(0, 10).map((i) => ({ item: i, why: forLine(i) })),
      )}
    {:else if section.id === "popular"}
      {@render row("Popular", byPopularity.slice(0, 12).map((i) => ({ item: i, why: forLine(i) })))}
    {:else if section.id === "new"}
      {@render row("Recently added", byNewest.slice(0, 12).map((i) => ({ item: i, why: forLine(i) })))}
    {:else if section.id === "consoles"}
      <section class="store-row" aria-label="Consoles">
        <h2 class="section-title">Consoles <span class="count">{consoles.length}</span></h2>
        <div class="folder-grid" style="--per-row: {prefs.perRow}">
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

{#if shownItem}
  <AppInfo item={shownItem} canInstall={!installUnavailable} onClose={closeSheet} />
{/if}

<style>
  .none {
    padding: 40px 0;
    text-align: center;
  }

  /* Side-scrolling rows of small tiles. */
  .store-row {
    margin-bottom: 30px;
  }
  .tile-grid + .section-title {
    margin-top: 26px;
  }

</style>
