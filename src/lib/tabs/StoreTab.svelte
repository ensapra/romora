<script lang="ts">
  import ScrollRow from "../ScrollRow.svelte";
  import { onMount } from "svelte";
  import ConsoleArt from "../ConsoleArt.svelte";
  import FolderTile from "../FolderTile.svelte";
  import StoreArt from "../StoreArt.svelte";
  import StoreHero from "../StoreHero.svelte";
  import { howMade, kindLabel, portType } from "../ports";
  import { focusFirst, onAction } from "../gamepad.svelte";
  import { prefs } from "../prefs.svelte";
  import { api, inApp, openUrl, type Scan, type StoreItem } from "../api";
  import { consoleName, consoleRank } from "../consoles";
  import { installApp, lib, uninstallApp } from "../state.svelte";
  import { platform } from "../platform.svelte";

  let { query, items }: { query: string; items: StoreItem[] } = $props();

  /** The console folder that is open, like the Library's. */
  let folder = $state<string | null>(null);
  /** The item whose details sheet is open. */
  let sheet = $state<string | null>(null);
  let sizes = $state<Record<string, string>>({});
  let scans = $state<Record<string, Scan>>({});
  /** SHA-256 of each item's release file, for "Install anyway". */
  let hashes = $state<Record<string, string | null>>({});
  /** The flagged item whose "Install anyway" is waiting for a second click. */
  let confirming = $state<string | null>(null);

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
    peek(id);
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

  /** One line on VirusTotal's result for the file Install would download. */
  function scanLine(s: Scan): string {
    const of = `${s.flagged} of ${s.engines} engines`;
    switch (s.status) {
      case "clean":
        return `VirusTotal: clean (${s.engines} engines)`;
      case "caution":
        return `VirusTotal: ${of} flag it, often a false positive`;
      case "flagged":
        return `VirusTotal: ${of} flag it as malicious`;
      case "pending":
        return "VirusTotal: scan in progress";
      default:
        return "VirusTotal: not checked yet";
    }
  }

  async function installFromStore(i: StoreItem, accepted: string | null = null) {
    confirming = null;
    await installApp(i.id, i.name, accepted);
  }

  async function peek(id: string) {
    if (sizes[id]) return;
    sizes[id] = "…";
    try {
      const d = await api.resolveDownload(id);
      sizes[id] = `${d.version} · ${Math.max(1, Math.round(d.size / 1024 / 1024))} MB`;
      scans[id] = d.scan;
      hashes[id] = d.sha256;
    } catch {
      sizes[id] = "";
    }
  }
</script>

{#snippet card(i: StoreItem, inConsole?: string)}
  {@const app = installed.get(i.id)}
  {@const p = lib.progress[`app:${i.id}`]}
  <article class="item" onmouseenter={() => peek(i.id)} onfocusin={() => peek(i.id)}>
    <div class="item-art"><StoreArt item={i} console={inConsole} /></div>
    <div class="top">
      <h3>{i.name}</h3>
      <span class="kind">{kindLabel(i)}</span>
    </div>
    <p class="desc">{i.description ?? ""}{#if i.kind !== "emulator"}{" "}<span class="how">{howMade[portType(i)]}</span>{/if}</p>
    <p class="for muted">{forLine(i)}</p>
    {#if installUnavailable}<p class="muted small">Romora cannot install catalog apps on this device.</p>{/if}
    {#if scans[i.id] && !app}
      {@const s = scans[i.id]}
      {#if s.link}
        <button class="vt {s.status}" title="Open the VirusTotal report" onclick={() => openUrl(s.link!)}>{scanLine(s)}</button>
      {:else}
        <span class="vt {s.status}">{scanLine(s)}</span>
      {/if}
    {/if}
    <div class="foot">
      {#if p !== undefined}
        <div class="bar"><span style="width: {Math.round(p * 100)}%"></span></div>
        <span class="muted small">{Math.round(p * 100)}%</span>
      {:else if app}
        <span class="ok">Installed{app.version ? ` · ${app.version}` : ""}</span>
        <button
          class="btn small ghost"
          class:removing={lib.removing[i.id]}
          disabled={lib.removing[i.id]}
          onclick={() => uninstallApp(i.id, i.name)}
        >
          {#if lib.removing[i.id]}<span class="spin" aria-hidden="true"></span>Removing…{:else}Remove{/if}
        </button>
      {:else}
        <span class="muted small">{sizes[i.id] ?? ""}</span>
        {#if installUnavailable}
          <span class="muted small">Unavailable</span>
        {:else if scans[i.id]?.status !== "flagged"}
          <button class="btn small primary" onclick={() => installFromStore(i)}>Install</button>
        {:else if confirming === i.id}
          <span class="anyway">
            <button class="btn small danger" onclick={() => installFromStore(i, hashes[i.id])}
              >Yes, install</button
            >
            <button class="btn small ghost" aria-label="Don't install" onclick={() => (confirming = null)}>✕</button>
          </span>
        {:else}
          <button class="btn small ghost" onclick={() => (confirming = i.id)}>Install anyway</button>
        {/if}
      {/if}
    </div>
  </article>
{/snippet}

{#snippet tile(i: StoreItem, why: string, inConsole?: string)}
  <button class="tile" class:square={i.kind === "emulator"} data-card data-item={i.id} onclick={() => openSheet(i.id)}>
    <span class="tile-art"><StoreArt item={i} console={inConsole} ribbon={false} /></span>
    <span class="tile-details">
      <span class="tile-name">{i.name}</span>
      <span class="tile-why">{why}</span>
    </span>
    {#if installed.has(i.id)}<span class="tile-tag">Installed</span>{/if}
  </button>
{/snippet}

{#snippet row(title: string, list: { item: StoreItem; why: string; console?: string }[])}
  {#if list.length}
    <section class="store-row" aria-label={title}>
      <h2 class="section-title">{title} <span class="count">{list.length}</span></h2>
      <ScrollRow label={title}>
        {#each list as x (x.item.id)}{@render tile(x.item, x.why, x.console)}{/each}
      </ScrollRow>
    </section>
  {/if}
{/snippet}

{#if q}
  {#if results.length}
    <h2 class="section-title">Results <span class="count">{results.length}</span></h2>
    <div class="grid">{#each results as i (i.id)}{@render card(i)}{/each}</div>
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
    <div class="tile-grid square">{#each shownFolder.emulators as i (i.id)}{@render tile(i, "Emulator", shownFolder.id)}{/each}</div>
  {/if}
{:else}
  {#each prefs.storeSections.filter((s) => s.on) as section (section.id)}
    {#if section.id === "featured"}
      <StoreHero slides={featured} {forLine} installed={(id) => installed.has(id)} canInstall={!installUnavailable} onOpen={openSheet} />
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
  <div class="scrim" onclick={closeSheet} role="presentation"></div>
  <div class="sheet" role="dialog" aria-label={shownItem.name} data-nav-scope>
    <header>
      <h2>{shownItem.name}</h2>
      <button class="btn ghost" onclick={closeSheet}>Close</button>
    </header>
    {@render card(shownItem)}
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgba(6, 7, 10, 0.72);
    z-index: 20;
  }
  .sheet {
    position: fixed;
    --sheet-w: 560px;
    z-index: 21;
    left: 50%;
    top: calc(var(--titlebar, 0px) + 40px);
    transform: translateX(-50%);
    width: min(var(--sheet-w), calc(100% - 32px));
    max-height: calc(100vh - var(--titlebar, 0px) - 80px);
    overflow-y: auto;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 18px;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .sheet header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 14px;
  }
  .sheet h2 {
    margin: 0;
    font-size: 1.2rem;
  }
  .sheet p {
    margin: 2px 0 0;
  }
  .none {
    padding: 40px 0;
    text-align: center;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 14px;
  }
  .item {
    background: var(--surface);
    border-radius: var(--radius);
    padding: 18px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    border: 2px solid transparent;
  }
  .item:focus-within {
    border-color: var(--line);
  }
  .top {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 10px;
    margin-top: 6px;
  }
  .item-art {
    position: relative;
    aspect-ratio: 16 / 9;
    margin: -18px -18px 4px;
    border-radius: var(--radius) var(--radius) 0 0;
    overflow: hidden;
  }
  .sheet .item {
    padding-top: 18px;
  }

  /* Side-scrolling rows of small tiles. */
  .store-row {
    margin-bottom: 30px;
  }
  /* Tiles: the picture with its name on a faded foot, like a game card. Ports are wide,
     emulators square at the same height. */
  .tile {
    --tile-h: 132px;
    position: relative;
    flex: none;
    width: calc(var(--tile-h) * 16 / 9);
    height: var(--tile-h);
    border: 2px solid transparent;
    border-radius: var(--radius);
    padding: 0;
    overflow: hidden;
    background: var(--surface);
    text-align: left;
    transition: transform 0.15s, border-color 0.15s;
  }
  .tile.square {
    width: var(--tile-h);
  }
  .tile:hover,
  .tile:focus-visible {
    transform: translateY(-2px);
    border-color: var(--accent);
    outline: none;
  }
  .tile-art {
    position: absolute;
    inset: 0;
  }
  .tile-details {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    flex-direction: column;
    padding: 16px 10px 8px;
    background: linear-gradient(to bottom, rgba(10, 12, 17, 0), rgba(10, 12, 17, 0.7) 14px, rgba(10, 12, 17, 0.9) 100%);
    color: #fff;
  }
  .tile-name {
    font-weight: 600;
    line-height: 1.25;
  }
  .tile-why {
    font-size: 0.75rem;
    color: #d3d7df;
  }
  .tile-name,
  .tile-why {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tile-tag {
    position: absolute;
    top: 8px;
    right: 8px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 0.62rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    padding: 2px 7px;
  }
  .tile-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 14px;
  }
  .tile-grid.square {
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
  }
  .tile-grid .tile {
    width: auto;
    height: auto;
    aspect-ratio: 16 / 9;
  }
  .tile-grid .tile.square {
    aspect-ratio: 1;
  }
  .tile-grid + .section-title {
    margin-top: 26px;
  }

  @media (max-width: 600px) {
    .tile {
      --tile-h: 112px;
    }
    .tile-grid {
      grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    }
    .tile-grid.square {
      grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
    }
  }
</style>
