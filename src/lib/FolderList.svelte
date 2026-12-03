<script lang="ts">
  import { onMount } from "svelte";
  import { api, onMoveProgress, pickFolder, type Folder, type Place } from "./api";

  let { canPick = true }: { canPick?: boolean } = $props();

  const labels: Record<Place, { name: string; hint: string }> = {
    roms: { name: "Games", hint: "Downloaded games" },
    saves: { name: "Saves", hint: "Save files and their backups" },
    emulators: { name: "Emulators", hint: "Installed emulators" },
    recomps: { name: "Recomps", hint: "Installed recomps" },
  };

  let folders = $state<Folder[]>([]);
  let error = $state("");
  let pending = $state<{ place: Place; path: string | null } | null>(null);
  let moving = $state<{ place: Place; done: number; total: number } | null>(null);

  onMount(() => {
    api.storageFolders().then((f) => (folders = f)).catch((e) => (error = String(e)));
    return onMoveProgress((p) => {
      if (moving) moving = p;
    });
  });

  function size(n: number) {
    if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
    if (n >= 1e6) return `${Math.round(n / 1e6)} MB`;
    if (n > 0) return `${Math.max(1, Math.round(n / 1e3))} KB`;
    return "Empty";
  }

  async function change(f: Folder) {
    error = "";
    const path = await pickFolder(`Choose a folder for ${labels[f.place].name.toLowerCase()}`);
    if (!path || path === f.path) return;
    if (f.size > 0) pending = { place: f.place, path };
    else apply(f.place, path);
  }

  function reset(f: Folder) {
    error = "";
    if (f.size > 0) pending = { place: f.place, path: null };
    else apply(f.place, null);
  }

  async function apply(place: Place, path: string | null) {
    pending = null;
    moving = { place, done: 0, total: 0 };
    try {
      folders = await api.setStorageFolder(place, path);
    } catch (e) {
      error = String(e);
    } finally {
      moving = null;
    }
  }

  const target = (p: { place: Place; path: string | null }) =>
    p.path ?? folders.find((f) => f.place === p.place)?.default_path ?? "";
</script>

<div class="folders">
  {#each folders as f (f.place)}
    <div class="folder">
      <div class="info">
        <span class="name">{labels[f.place].name}<span class="muted size">{size(f.size)}</span></span>
        <span class="path muted" title={f.path}>{f.path}</span>
      </div>
      {#if canPick}
        <div class="buttons">
          {#if !f.is_default}
            <button class="btn ghost small" onclick={() => reset(f)} disabled={!!moving}>Default</button>
          {/if}
          <button class="btn small" onclick={() => change(f)} disabled={!!moving}>Change</button>
        </div>
      {/if}

      {#if pending?.place === f.place}
        <div class="confirm">
          <p>
            Move {size(f.size)} of {labels[f.place].name.toLowerCase()} to <strong>{target(pending)}</strong>? Everything is
            copied and checked before the old copy is removed.
          </p>
          <div class="buttons">
            <button class="btn ghost small" onclick={() => (pending = null)}>Cancel</button>
            <button class="btn primary small" onclick={() => apply(f.place, pending!.path)}>Move</button>
          </div>
        </div>
      {/if}

      {#if moving?.place === f.place}
        <div class="progress" role="progressbar" aria-label="Moving {labels[f.place].name}">
          <span style="width: {moving.total ? (moving.done / moving.total) * 100 : 8}%"></span>
        </div>
        <span class="muted small">
          Moving{moving.total ? ` ${size(moving.done)} of ${size(moving.total)}` : "…"}
        </span>
      {/if}
    </div>
  {/each}
  {#if !canPick}
    <p class="muted small">Choosing other folders on this device is coming soon.</p>
  {/if}
  {#if error}<p class="error small">{error}</p>{/if}
</div>

<style>
  .folders {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .folder {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px 12px;
    background: var(--surface-2);
    border-radius: 12px;
    padding: 10px 12px;
  }
  .info {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    font-weight: 600;
  }
  .size {
    font-weight: 400;
    font-size: 0.8rem;
    margin-left: 8px;
  }
  .path {
    font-size: 0.8rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    direction: rtl;
    text-align: left;
  }
  .buttons {
    display: flex;
    gap: 6px;
    justify-content: flex-end;
  }
  .small {
    font-size: 0.85rem;
  }
  .btn.small {
    padding: 6px 12px;
  }
  .confirm,
  .progress,
  .folder > .muted.small {
    grid-column: 1 / -1;
  }
  .confirm p {
    margin: 4px 0 8px;
    font-size: 0.88rem;
  }
  .progress {
    height: 6px;
    border-radius: 3px;
    background: var(--line);
    overflow: hidden;
  }
  .progress span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
  }
  p {
    margin: 0;
  }
</style>
