<script lang="ts">
  import ScrollRow from "../ScrollRow.svelte";
  import { onMount } from "svelte";
  import ConsoleArt from "../ConsoleArt.svelte";
  import RecompArt from "../RecompArt.svelte";
  import { howMade, kindLabel, portType } from "../ports";
  import { focusFirst, onAction } from "../gamepad.svelte";
  import { prefs } from "../prefs.svelte";
  import { api, inApp, openUrl, type Scan, type StoreItem } from "../api";
  import { consoleName, consoleRank } from "../consoles";
  import { installApp, lib, uninstallApp } from "../state.svelte";
  import { platform } from "../platform.svelte";
  import { openExternalInstaller } from "../platform/applications";

  let { query, items }: { query: string; items: StoreItem[] } = $props();

  let kind = $state<"all" | "port" | "emulator">("all");
  let console_ = $state("all");
  /** Open sheet: a console id, or a ported game key. */
  let sheet = $state<string | null>(null);
  let sizes = $state<Record<string, string>>({});
  let downloadErrors = $state<Record<string, string>>({});
  let scans = $state<Record<string, Scan>>({});
  /** SHA-256 of each item's release file, for "Install anyway". */
  let hashes = $state<Record<string, string | null>>({});
  /** The flagged item whose "Install anyway" is waiting for a second click. */
  let confirming = $state<string | null>(null);

  const name = consoleName;
  const rank = consoleRank;

  const consolesOf = (i: StoreItem) => (i.kind !== "emulator" ? [...new Set(i.games.map((g) => g.platform))] : i.systems);
  const q = $derived(query.trim().toLowerCase());
  const matches = (i: StoreItem) =>
    (i.name + " " + i.games.map((g) => g.title).join(" ") + " " + consolesOf(i).map(name).join(" ")).toLowerCase().includes(q);

  const consoles = $derived(
    [...new Set(items.filter((i) => kind === "all" || i.kind === kind).flatMap(consolesOf))].sort((a, b) => rank(a) - rank(b)),
  );
  const inConsole = (i: StoreItem) => console_ === "all" || consolesOf(i).includes(console_);

  const recomps = $derived(items.filter((i) => i.kind !== "emulator" && inConsole(i) && matches(i)));
  const emulators = $derived(items.filter((i) => i.kind === "emulator" && inConsole(i) && matches(i)));
  /** Each console with every emulator that plays it; an emulator for several consoles appears under each. */
  const byConsole = $derived(
    [...new Set(emulators.flatMap((e) => e.systems))]
      .filter((s) => console_ === "all" || s === console_)
      .sort((a, b) => rank(a) - rank(b))
      .map((s) => ({ id: s, list: emulators.filter((e) => e.systems.includes(s)) })),
  );
  const installed = $derived(new Map(lib.apps.map((a) => [a.id, a])));
  const externalApk = $derived(inApp && platform.info.os === "android" && !platform.info.capabilities.managed_app_installation);
  const installUnavailable = $derived(inApp && !platform.info.capabilities.managed_app_installation && !externalApk);
  /** Every port is just a "Port" on its tile; how it was made is in its description. */
  const ribbon = (_list: StoreItem[]) => "Port";

  /** Each game with every port of it. */
  const byGame = $derived.by(() => {
    const groups = new Map<string, { key: string; title: string; platform: string; list: StoreItem[] }>();
    for (const r of recomps) {
      for (const g of r.games) {
        if (console_ !== "all" && g.platform !== console_) continue;
        const key = `${g.platform}|${g.title}`;
        if (!groups.has(key)) groups.set(key, { key, title: g.title, platform: g.platform, list: [] });
        groups.get(key)!.list.push(r);
      }
    }
    return [...groups.values()].sort((a, b) => a.title.localeCompare(b.title));
  });
  const shownConsole = $derived(sheet ? byConsole.find((c) => c.id === sheet) : undefined);
  const shownGame = $derived(sheet ? byGame.find((g) => g.key === sheet) : undefined);

  function openSheet(id: string) {
    sheet = id;
    queueMicrotask(() => focusFirst());
  }

  function closeSheet() {
    const id = sheet;
    sheet = null;
    queueMicrotask(() => document.querySelector<HTMLElement>(`.console[data-id="${CSS.escape(id ?? "")}"]`)?.focus());
  }

  onMount(() =>
    onAction((a) => {
      if (a === "back" && sheet) {
        closeSheet();
        return true;
      }
    }),
  );

  function setKind(k: typeof kind) {
    kind = k;
    if (console_ !== "all" && !items.some((i) => (k === "all" || i.kind === k) && consolesOf(i).includes(console_))) console_ = "all";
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

  function rememberDownload(id: string, d: Awaited<ReturnType<typeof api.resolveDownload>>) {
    sizes[id] = `${d.version} · ${Math.max(1, Math.round(d.size / 1024 / 1024))} MB`;
    scans[id] = d.scan;
    hashes[id] = d.sha256;
    delete downloadErrors[id];
  }

  async function installFromStore(i: StoreItem, accepted: string | null = null) {
    if (!externalApk) {
      await installApp(i.id, i.name, accepted);
      return;
    }
    try {
      const result = await openExternalInstaller(i.id, accepted);
      const { download } = result;
      rememberDownload(i.id, download);
      if (result.status === "changed") {
        confirming = null;
        lib.notice = `${i.name}'s APK changed since you reviewed it. Review the updated scan before opening it.`;
        return;
      }
      if (result.status === "review") {
        confirming = i.id;
        return;
      }
      confirming = null;
      lib.notice = `Opened ${i.name}'s APK. Android will ask you to install it; Romora cannot verify the installation.`;
    } catch (error) {
      downloadErrors[i.id] = String(error);
      confirming = null;
      lib.notice = `Could not open ${i.name}'s APK: ${error}`;
    }
  }

  async function peek(id: string) {
    if (sizes[id]) return;
    sizes[id] = "…";
    try {
      const d = await api.resolveDownload(id);
      sizes[id] = `${d.version} · ${Math.max(1, Math.round(d.size / 1024 / 1024))} MB`;
      scans[id] = d.scan;
      hashes[id] = d.sha256;
      delete downloadErrors[id];
    } catch (error) {
      sizes[id] = "";
      downloadErrors[id] = String(error);
    }
  }
</script>

<div class="filters">
  <div class="filter" role="radiogroup" aria-label="Show">
    {#each [["all", "All"], ["port", "Ports"], ["emulator", "Emulators"]] as [id, label] (id)}
      <button role="radio" aria-checked={kind === id} class:on={kind === id} onclick={() => setKind(id as typeof kind)}>{label}</button>
    {/each}
  </div>
  <div class="chips"><ScrollRow label="Consoles">
    <button class="chip" class:on={console_ === "all"} onclick={() => (console_ = "all")}>All consoles</button>
    {#each consoles as c (c)}
      <button class="chip" class:on={console_ === c} onclick={() => (console_ = c)}>{name(c)}</button>
    {/each}
  </ScrollRow></div>
</div>

{#snippet card(i: StoreItem)}
  {@const app = installed.get(i.id)}
  {@const p = lib.progress[`app:${i.id}`]}
  <article class="item" onmouseenter={() => peek(i.id)} onfocusin={() => peek(i.id)}>
    <div class="top">
      <span class="badge" class:recomp={i.kind !== "emulator"}>{i.name.slice(0, 1)}</span>
      <span class="kind">{kindLabel(i)}</span>
    </div>
    <h3>{i.name}</h3>
    <p class="desc">{i.description ?? ""}{#if i.kind !== "emulator"}{" "}<span class="how">{howMade[portType(i)]}</span>{/if}</p>
    <p class="for muted">{forLine(i)}</p>
    {#if externalApk}<p class="muted small">Opens the APK for Android to install. Romora cannot track whether installation succeeds.</p>{/if}
    {#if installUnavailable}<p class="muted small">Romora cannot install catalog apps on this device.</p>{/if}
    {#if externalApk && downloadErrors[i.id]}<p class="error small">Android install unavailable: {downloadErrors[i.id]}</p>{/if}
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
        <span class="ok">Installed · {app.version}</span>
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
        {:else if externalApk && downloadErrors[i.id]}
          <span class="muted small">Unavailable</span>
        {:else if scans[i.id]?.status !== "flagged"}
          <button class="btn small primary" onclick={() => installFromStore(i)}>{externalApk ? "Open APK" : "Install"}</button>
        {:else if confirming === i.id}
          <span class="anyway">
            <button class="btn small danger" onclick={() => installFromStore(i, hashes[i.id])}
              >{externalApk ? "Open flagged APK" : "Yes, install"}</button
            >
            <button class="btn small ghost" aria-label="Don't install" onclick={() => (confirming = null)}>✕</button>
          </span>
        {:else}
          <button class="btn small ghost" onclick={() => (confirming = i.id)}>{externalApk ? "Open APK anyway" : "Install anyway"}</button>
        {/if}
      {/if}
    </div>
  </article>
{/snippet}

{#if kind !== "emulator" && byGame.length}
  {#if kind === "all"}<h2 class="section section-title">Ports <span class="count">{byGame.length} games</span></h2>{/if}
  <div class="consoles" style="--per-row: {prefs.perRow}">
    {#each byGame as g (g.key)}
      {@const count = g.list.filter((r) => installed.has(r.id)).length}
      <button class="console" class:off={count === 0} data-card data-id={g.key} onclick={() => openSheet(g.key)}>
        <span class="art"><RecompArt title={g.title} platform={g.platform} console={name(g.platform)} label={ribbon(g.list)} /></span>
        <span class="cname">{g.title}</span>
        <span class="muted small">
          {count ? `${count} installed` : "None installed"} · {g.list.length} port{g.list.length === 1 ? "" : "s"}
        </span>
      </button>
    {/each}
  </div>
{/if}

{#if kind !== "port" && byConsole.length}
  {#if kind === "all"}<h2 class="section section-title">Emulators <span class="count">{byConsole.length} consoles</span></h2>{/if}
  <div class="consoles" style="--per-row: {prefs.perRow}">
    {#each byConsole as c (c.id)}
      {@const count = c.list.filter((e) => installed.has(e.id)).length}
      <button class="console" class:off={count === 0} data-card data-id={c.id} onclick={() => openSheet(c.id)}>
        <span class="art"><ConsoleArt id={c.id} /></span>
        <span class="cname">{name(c.id)}</span>
        <span class="muted small">
          {count ? `${count} installed` : "None installed"} · {c.list.length} available
        </span>
      </button>
    {/each}
  </div>
{/if}

{#if shownConsole}
  <div class="scrim" onclick={closeSheet} role="presentation"></div>
  <div class="sheet" role="dialog" aria-label="{name(shownConsole.id)} emulators" data-nav-scope>
    <header>
      <span class="sheet-art"><ConsoleArt id={shownConsole.id} /></span>
      <div>
        <h2>{name(shownConsole.id)}</h2>
        <p class="muted small">Emulators that play {name(shownConsole.id)} games</p>
      </div>
      <button class="btn ghost" onclick={closeSheet}>Close</button>
    </header>
    <div class="grid">
      {#each shownConsole.list as i (i.id)}{@render card(i)}{/each}
    </div>
  </div>
{:else if shownGame}
  <div class="scrim" onclick={closeSheet} role="presentation"></div>
  <div class="sheet" role="dialog" aria-label="Ports of {shownGame.title}" data-nav-scope>
    <header>
      <span class="sheet-art"><RecompArt title={shownGame.title} platform={shownGame.platform} console={name(shownGame.platform)} label={ribbon(shownGame.list)} /></span>
      <div>
        <h2>{shownGame.title}</h2>
        <p class="muted small">
          Native PC versions of the {name(shownGame.platform)} game: recompilations, decompilation ports and other
          ports. Most need your own copy of the game to build from.
        </p>
      </div>
      <button class="btn ghost" onclick={closeSheet}>Close</button>
    </header>
    <div class="grid">
      {#each shownGame.list as i (i.id)}{@render card(i)}{/each}
    </div>
  </div>
{/if}

{#if !byGame.length && !byConsole.length}
  <p class="muted none">Nothing matches{q ? ` “${query.trim()}”` : ""}{console_ !== "all" ? ` for ${name(console_)}` : ""}.</p>
{/if}

<style>
  .filters {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-bottom: 22px;
  }
  .filter {
    align-self: flex-start;
    display: inline-grid;
    grid-auto-flow: column;
    gap: 4px;
    padding: 4px;
    background: var(--surface);
    border-radius: 12px;
  }
  .chips {
    min-width: 0;
  }
  .chip {
    border: 0;
    border-radius: 999px;
    padding: 7px 14px;
    background: var(--surface);
    color: var(--muted);
    white-space: nowrap;
    font-size: 0.88rem;
    font-weight: 500;
  }
  .chip.on {
    background: var(--text);
    color: var(--bg);
  }
  .section {
    margin: 8px 0 14px;
  }
  .consoles + .section {
    margin-top: 34px;
  }
  .consoles {
    display: grid;
    grid-template-columns: repeat(var(--per-row, 6), minmax(0, 1fr));
    gap: 22px 18px;
  }
  @media (max-width: 600px) {
    .consoles {
      grid-template-columns: repeat(min(var(--per-row, 3), 3), minmax(0, 1fr));
      gap: 16px 12px;
    }
  }
  .console {
    border: 0;
    background: transparent;
    padding: 0;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .console .art {
    position: relative;
    aspect-ratio: 4 / 3;
    border-radius: var(--radius);
    overflow: hidden;
    border: 2px solid transparent;
    transition: transform 0.15s, border-color 0.15s, filter 0.2s;
  }
  .console:hover .art,
  .console:focus-visible .art {
    transform: translateY(-2px);
    border-color: var(--accent);
  }
  .console:focus-visible {
    outline: none;
  }
  /* Same as a game that isn't downloaded: grey until an emulator for it is installed. */
  .console.off .art {
    filter: grayscale(1) brightness(0.6);
  }
  .cname {
    font-weight: 600;
    margin-top: 4px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .console .small {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .scrim {
    position: fixed;
    inset: 0;
    background: rgba(6, 7, 10, 0.72);
    z-index: 20;
  }
  .sheet {
    position: fixed;
    z-index: 21;
    left: 50%;
    top: calc(var(--titlebar, 0px) + 40px);
    transform: translateX(-50%);
    width: min(900px, calc(100% - 32px));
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
    display: grid;
    grid-template-columns: 72px minmax(0, 1fr) auto;
    gap: 14px;
    align-items: center;
  }
  .sheet-art {
    position: relative;
    aspect-ratio: 4 / 3;
    border-radius: 10px;
    overflow: hidden;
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
  .filter button {
    border: 0;
    background: transparent;
    border-radius: 9px;
    padding: 8px 16px;
    font-weight: 600;
    font-size: 0.88rem;
    color: var(--muted);
  }
  .filter button.on {
    background: var(--surface-2);
    color: var(--text);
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
    align-items: center;
    margin-bottom: 6px;
  }
  .badge {
    width: 40px;
    height: 40px;
    border-radius: 11px;
    display: grid;
    place-items: center;
    font-weight: 700;
    background: var(--surface-2);
    color: #7aa7ff;
  }
  .badge.recomp {
    color: var(--accent);
  }
  .kind {
    font-size: 0.75rem;
    color: var(--muted);
  }
  h3 {
    margin: 0;
    font-size: 1.05rem;
  }
  .desc {
    margin: 0;
    font-size: 0.88rem;
    color: var(--text-2);
    line-height: 1.45;
  }
  .for {
    margin: 0;
    font-size: 0.8rem;
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-top: auto;
    padding-top: 12px;
    min-height: 46px;
  }
  .small {
    font-size: 0.82rem;
  }
  .btn.small {
    padding: 7px 14px;
  }
  .anyway {
    display: flex;
    gap: 6px;
  }
  .btn.danger {
    background: var(--danger);
    color: var(--bg);
  }
  .vt {
    align-self: flex-start;
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    font-size: 0.78rem;
    text-align: left;
    color: var(--muted);
  }
  button.vt {
    cursor: pointer;
  }
  button.vt:hover {
    text-decoration: underline;
  }
  .vt.clean {
    color: var(--accent);
  }
  .vt.caution {
    color: var(--caution);
  }
  .vt.flagged {
    color: var(--danger);
  }
  .ok {
    color: var(--accent);
    font-size: 0.85rem;
    font-weight: 600;
  }
  .bar {
    flex: 1;
    height: 6px;
    border-radius: 3px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.2s linear;
  }
  .how {
    color: var(--muted);
  }
  .removing {
    gap: 6px;
  }
  .spin {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 2px solid currentColor;
    border-right-color: transparent;
    animation: spin 0.7s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
