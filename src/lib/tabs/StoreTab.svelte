<script lang="ts">
  import { api, type StoreItem } from "../api";
  import { installApp, lib, uninstallApp } from "../state.svelte";

  let { query, items }: { query: string; items: StoreItem[] } = $props();

  let kind = $state<"all" | "recomp" | "emulator">("all");
  let confirmRemove = $state<string | null>(null);
  let sizes = $state<Record<string, string>>({});

  const shown = $derived(
    items.filter(
      (i) =>
        (kind === "all" || i.kind === kind) &&
        (i.name + " " + i.games.map((g) => g.title).join(" ")).toLowerCase().includes(query.trim().toLowerCase()),
    ),
  );
  const installed = $derived(new Map(lib.apps.map((a) => [a.id, a])));

  const systemNames: Record<string, string> = {
    psx: "PlayStation", ps2: "PS2", ps3: "PS3", ps4: "PS4", psp: "PSP", psvita: "PS Vita",
    n64: "N64", nds: "DS", "3ds": "3DS", gba: "GBA", gb: "Game Boy", gbc: "GBC", snes: "SNES", nes: "NES",
    wiiu: "Wii U", xbox: "Xbox", xbox360: "Xbox 360", dc: "Dreamcast", genesis: "Genesis", sms: "Master System",
    pce: "PC Engine", ngp: "Neo Geo Pocket", ws: "WonderSwan",
  };

  function forLine(i: StoreItem) {
    if (i.kind === "recomp") return i.games.map((g) => `${g.title} (${systemNames[g.platform] ?? g.platform})`).join(", ");
    return i.systems.map((s) => systemNames[s] ?? s).join(" · ");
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

<div class="filter" role="radiogroup" aria-label="Show">
  {#each [["all", "All"], ["recomp", "Recomps"], ["emulator", "Emulators"]] as [id, label] (id)}
    <button role="radio" aria-checked={kind === id} class:on={kind === id} onclick={() => (kind = id as typeof kind)}>{label}</button>
  {/each}
</div>

<div class="grid">
  {#each shown as i (i.id)}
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
  {/each}
</div>

<style>
  .filter {
    display: inline-grid;
    grid-auto-flow: column;
    gap: 4px;
    padding: 4px;
    background: var(--surface);
    border-radius: 12px;
    margin-bottom: 20px;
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
