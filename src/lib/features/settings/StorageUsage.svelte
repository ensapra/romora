<script lang="ts">
  import { onMount } from "svelte";
  import { api, onSavesSynced, type Storage } from "$lib/api/api";
  import { lib } from "$lib/state/state.svelte";
  import { art } from "$lib/state/artwork.svelte";
  import ConfirmButton from "$lib/ui/ConfirmButton.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";

  /** How much room games, ports and emulators, saves and artwork take, against the free space. */
  let storage = $state<Storage | null>(null);
  let synced = $state(0);
  onMount(() => onSavesSynced(() => synced++));
  const onDevice = $derived(lib.games.filter((g) => g.downloaded).length);

  // Recount whenever a game or app is added or removed.
  $effect(() => {
    void onDevice;
    void lib.apps.length;
    void art.version; // the artwork cache may have been cleared
    void synced; // a sync brought saves down or set some aside
    api.storageUsage().then((s) => (storage = s)).catch(() => {});
  });

  /** Android: what the app container of earlier betas left; Romora copied its saves to the backups. */
  let container = $state({ size: 0, not_copied: 0 });
  let clearing = $state(false);
  let clearError = $state("");
  const loadContainer = () => api.oldContainer().then((c) => (container = c)).catch(() => {});
  onMount(loadContainer);
  async function clearContainer() {
    clearing = true;
    clearError = "";
    try {
      await api.clearOldContainer();
    } catch (e) {
      clearError = String(e);
    }
    await loadContainer();
    clearing = false;
  }

  function size(n: number) {
    if (n >= 1e12) return `${(n / 1e12).toFixed(1)} TB`;
    if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
    if (n >= 1e6) return `${Math.round(n / 1e6)} MB`;
    return `${Math.max(0, Math.round(n / 1e3))} KB`;
  }

  const pct = (n: number) => (storage?.total ? `${Math.max(0.5, (n / storage.total) * 100)}%` : "0%");
  const other = $derived(
    storage?.total && storage.free != null ? Math.max(0, storage.total - storage.free - storage.roms - storage.apps - storage.saves - storage.covers) : 0,
  );
</script>

{#if storage}
  <section class="storage" aria-label="Storage">
    <div class="legend">
      <span><i class="dot roms"></i>Games <strong>{size(storage.roms)}</strong></span>
      <span><i class="dot apps"></i>Ports and emulators <strong>{size(storage.apps)}</strong></span>
      <span><i class="dot saves"></i>Saves <strong>{size(storage.saves)}</strong></span>
      <span><i class="dot covers"></i>Artwork <strong>{size(storage.covers)}</strong></span>
      {#if storage.free != null}
        <span class="free">{size(storage.free)} free{storage.total ? ` of ${size(storage.total)}` : ""}</span>
      {/if}
    </div>
    {#if storage.total}
      <div class="bar">
        <span class="roms" style="width: {pct(storage.roms)}"></span>
        <span class="apps" style="width: {pct(storage.apps)}"></span>
        <span class="saves" style="width: {pct(storage.saves)}"></span>
        <span class="covers" style="width: {pct(storage.covers)}"></span>
        <span class="other" style="width: {pct(other)}"></span>
      </div>
    {/if}
  </section>
{/if}
{#if container.size}
  <SettingRow>
    {#snippet caption()}
      <span>Old app container · {size(container.size)}<span class="muted sub">
        Romora no longer keeps apps inside itself. {container.not_copied
          ? `Saves of ${container.not_copied} ${container.not_copied === 1 ? "game" : "games"} aren't copied out of it yet; Romora tries again each time it starts`
          : "The saves in it are in each game's backups"}
      </span></span>
    {/snippet}
    <ConfirmButton label={clearing ? "Clearing…" : "Clear"} ariaLabel="Clear old app container" confirmLabel="Delete it for good?" disabled={clearing} onConfirm={clearContainer} />
  </SettingRow>
  {#if clearError}<p class="error small" role="alert">{clearError}</p>{/if}
{/if}

<style>
  .storage {
    background: var(--surface);
    border-radius: var(--radius);
    padding: 12px 16px;
    margin-bottom: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 20px;
    font-size: var(--font-small);
    color: var(--muted);
  }
  .legend strong {
    color: var(--text);
    margin-left: 4px;
    font-weight: 600;
  }
  .legend .free {
    margin-left: auto;
  }
  .dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    margin-right: 7px;
  }
  .bar {
    display: flex;
    height: 6px;
    border-radius: var(--radius-2xs);
    overflow: hidden;
    background: var(--surface-2);
  }
  .roms {
    background: var(--accent);
  }
  .apps.dot,
  .bar .apps {
    background: #7aa7ff;
  }
  .saves.dot,
  .bar .saves {
    background: var(--step-rom);
  }
  .covers {
    background: var(--star);
  }
  .other {
    background: var(--faint);
  }
</style>
