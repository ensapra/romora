<script lang="ts">
  import { slide } from "svelte/transition";
  import { api, type StoreItem } from "../api";
  import { installApp, lib, uninstallApp } from "../state.svelte";

  let { query, items }: { query: string; items: StoreItem[] } = $props();

  let kind = $state<"all" | "recomp" | "emulator">("all");
  let console_ = $state("all");
  let open = $state<Record<string, boolean>>({});
  let confirmRemove = $state<string | null>(null);
  let sizes = $state<Record<string, string>>({});

  // Display names, in shelf order: Nintendo, Sony, Microsoft, Sega, others.
  const systemNames: Record<string, string> = {
    nes: "NES", snes: "SNES", n64: "Nintendo 64", gb: "Game Boy", gbc: "Game Boy Color", gba: "Game Boy Advance",
    nds: "Nintendo DS", "3ds": "Nintendo 3DS", wiiu: "Wii U",
    psx: "PlayStation", ps2: "PlayStation 2", ps3: "PlayStation 3", ps4: "PlayStation 4", psp: "PSP", psvita: "PS Vita",
    xbox: "Xbox", xbox360: "Xbox 360",
    sms: "Master System", genesis: "Genesis / Mega Drive", dc: "Dreamcast",
    pce: "PC Engine", ngp: "Neo Geo Pocket", ws: "WonderSwan",
  };
  const order = Object.keys(systemNames);
  const name = (s: string) => systemNames[s] ?? s;
  const rank = (s: string) => (order.includes(s) ? order.indexOf(s) : order.length);

  const consolesOf = (i: StoreItem) => (i.kind === "recomp" ? [...new Set(i.games.map((g) => g.platform))] : i.systems);
  const q = $derived(query.trim().toLowerCase());
  const matches = (i: StoreItem) =>
    (i.name + " " + i.games.map((g) => g.title).join(" ") + " " + consolesOf(i).map(name).join(" ")).toLowerCase().includes(q);

  const consoles = $derived(
    [...new Set(items.filter((i) => kind === "all" || i.kind === kind).flatMap(consolesOf))].sort((a, b) => rank(a) - rank(b)),
  );
  const inConsole = (i: StoreItem) => console_ === "all" || consolesOf(i).includes(console_);

  const recomps = $derived(items.filter((i) => i.kind === "recomp" && inConsole(i) && matches(i)));
  const emulators = $derived(items.filter((i) => i.kind === "emulator" && inConsole(i) && matches(i)));
  /** Each console with every emulator that plays it; an emulator for several consoles appears under each. */
  const byConsole = $derived(
    [...new Set(emulators.flatMap((e) => e.systems))]
      .filter((s) => console_ === "all" || s === console_)
      .sort((a, b) => rank(a) - rank(b))
      .map((s) => ({ id: s, list: emulators.filter((e) => e.systems.includes(s)) })),
  );
  const installed = $derived(new Map(lib.apps.map((a) => [a.id, a])));
  // Open everything while searching or when one console is picked.
  const expanded = (id: string) => open[id] ?? (q !== "" || console_ !== "all");

  function setKind(k: typeof kind) {
    kind = k;
    if (console_ !== "all" && !items.some((i) => (k === "all" || i.kind === k) && consolesOf(i).includes(console_))) console_ = "all";
  }

  function forLine(i: StoreItem) {
    if (i.kind === "recomp") return i.games.map((g) => `${g.title} (${name(g.platform)})`).join(", ");
    return i.systems.map(name).join(" · ");
  }

  async function peek(id: string) {
    if (sizes[id]) return;
    sizes[id] = "…";
    try {
      const d = await api.resolveDownload(id);
      sizes[id] = `${d.version} · ${Math.max(1, Math.round(d.size / 1024 / 1024))} MB`;
    } catch {
      sizes[id] = "";
    }
  }
</script>

<div class="filters">
  <div class="filter" role="radiogroup" aria-label="Show">
    {#each [["all", "All"], ["recomp", "Recomps"], ["emulator", "Emulators"]] as [id, label] (id)}
      <button role="radio" aria-checked={kind === id} class:on={kind === id} onclick={() => setKind(id as typeof kind)}>{label}</button>
    {/each}
  </div>
  <nav class="chips" aria-label="Consoles">
    <button class="chip" class:on={console_ === "all"} onclick={() => (console_ = "all")}>All consoles</button>
    {#each consoles as c (c)}
      <button class="chip" class:on={console_ === c} onclick={() => (console_ = c)}>{name(c)}</button>
    {/each}
  </nav>
</div>

{#snippet card(i: StoreItem)}
  {@const app = installed.get(i.id)}
  {@const p = lib.progress[`app:${i.id}`]}
  <article class="item" onmouseenter={() => peek(i.id)} onfocusin={() => peek(i.id)}>
    <div class="top">
      <span class="badge" class:recomp={i.kind === "recomp"}>{i.name.slice(0, 1)}</span>
      <span class="kind">{i.kind === "recomp" ? "Recomp" : "Emulator"}</span>
    </div>
    <h3>{i.name}</h3>
    <p class="desc">{i.description ?? ""}</p>
    <p class="for muted">{forLine(i)}</p>
    <div class="foot">
      {#if p !== undefined}
        <div class="bar"><span style="width: {Math.round(p * 100)}%"></span></div>
        <span class="muted small">{Math.round(p * 100)}%</span>
      {:else if app}
        <span class="ok">Installed · {app.version}</span>
        {#if confirmRemove === i.id}
          <button class="btn small danger" onclick={() => ((confirmRemove = null), uninstallApp(i.id))}>Remove</button>
        {:else}
          <button class="btn small ghost" onclick={() => (confirmRemove = i.id)}>Remove</button>
        {/if}
      {:else}
        <span class="muted small">{sizes[i.id] ?? ""}</span>
        <button class="btn small primary" onclick={() => installApp(i.id, i.name)}>Install</button>
      {/if}
    </div>
  </article>
{/snippet}

{#if kind !== "emulator" && recomps.length}
  {#if kind === "all"}<h2 class="section">Recomps <span>{recomps.length}</span></h2>{/if}
  <div class="grid">
    {#each recomps as i (i.id)}{@render card(i)}{/each}
  </div>
{/if}

{#if kind !== "recomp" && byConsole.length}
  {#if kind === "all"}<h2 class="section">Emulators by console <span>{byConsole.length}</span></h2>{/if}
  <div class="consoles">
    {#each byConsole as c (c.id)}
      {@const count = c.list.filter((e) => installed.has(e.id)).length}
      <section class="console" class:open={expanded(c.id)}>
        <button class="console-head" aria-expanded={expanded(c.id)} onclick={() => (open[c.id] = !expanded(c.id))}>
          <span class="cname">{name(c.id)}</span>
          <span class="muted small">
            {c.list.length} emulator{c.list.length === 1 ? "" : "s"}{count ? ` · ${count} installed` : ""}
          </span>
          <svg class="chev" viewBox="0 0 24 24"><path d="M6 9l6 6 6-6" /></svg>
        </button>
        {#if expanded(c.id)}
          <div class="grid inner" transition:slide={{ duration: 200 }}>
            {#each c.list as i (i.id)}{@render card(i)}{/each}
          </div>
        {/if}
      </section>
    {/each}
  </div>
{/if}

{#if !recomps.length && !byConsole.length}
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
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding: 2px 2px 4px;
    scrollbar-width: none;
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
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    font-weight: 600;
  }
  .section span {
    margin-left: 6px;
    color: var(--faint);
  }
  .grid + .section {
    margin-top: 34px;
  }
  .consoles {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .console {
    background: var(--surface);
    border-radius: var(--radius);
  }
  .console-head {
    width: 100%;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 14px;
    border: 0;
    background: transparent;
    padding: 14px 18px;
    text-align: left;
    border-radius: var(--radius);
  }
  .cname {
    font-weight: 600;
  }
  .chev {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: var(--muted);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.2s;
  }
  .console.open .chev {
    transform: rotate(180deg);
  }
  .grid.inner {
    padding: 0 12px 12px;
  }
  .grid.inner .item {
    background: var(--surface-2);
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
  .btn.danger {
    background: var(--danger);
    color: var(--accent-ink);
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
</style>
