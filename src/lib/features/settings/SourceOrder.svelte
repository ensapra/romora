<script lang="ts">
  // Which Addons give one kind of thing (covers, games, ports...) and in which order they're asked:
  // the first one that has it wins. Lives in the setting section it belongs to.
  import { onMount } from "svelte";
  import { api, onCatalogChanged, type AddonKind, type OrderItem } from "$lib/api/api";
  import { artworkChanged } from "$lib/state/artwork.svelte";

  let { kind, label }: { kind: AddonKind; label: string } = $props();
  let order = $state<OrderItem[] | null>(null);
  let error = $state("");

  const load = () => api.addonOrder(kind).then((o) => (order = o)).catch((e) => (error = String(e)));
  onMount(() => {
    load();
    return onCatalogChanged(load);
  });
  async function move(id: string, up: boolean) {
    try {
      order = await api.moveAddonIn(kind, id, up);
      // Covers come from another place first now: show them again.
      if (kind === "artwork") void artworkChanged();
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="order-block">
  <span class="order-label">{label}</span>
  {#if order === null}
    <p class="muted small">{error || "Loading…"}</p>
  {:else if order.length === 0}
    <p class="muted small">Nothing gives these yet.</p>
  {:else}
    <ol class="order" aria-label="{label} order">
      {#each order as { id, name }, i (id)}
        <li>
          <span class="pos">{i + 1}</span>
          <span class="name">{name}</span>
          {#if order.length > 1}
            <button class="btn ghost" disabled={i === 0} onclick={() => move(id, true)} aria-label="Move {name} up" title="Asked earlier">↑</button>
            <button class="btn ghost" disabled={i === order.length - 1} onclick={() => move(id, false)} aria-label="Move {name} down" title="Asked later">↓</button>
          {/if}
        </li>
      {/each}
    </ol>
  {/if}
  {#if error && order}<p class="error small">{error}</p>{/if}
</div>

<style>
  .order-block { display: flex; flex-direction: column; gap: 6px; }
  .order-label { font-size: var(--font-small); color: var(--muted); font-weight: 600; }
  .order { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  .order li { display: flex; align-items: center; gap: 10px; background: var(--surface); border-radius: var(--radius-control); padding: 4px 6px 4px 12px; min-height: 42px; }
  .pos { width: 1.2em; color: var(--muted); font-variant-numeric: tabular-nums; }
  .name { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .order .btn { padding: 4px 10px; }
  .small { font-size: var(--font-small); margin: 0; }
</style>
