<script lang="ts">
  import { onMount } from "svelte";
  import { api, onMoveProgress, pickFolder, type Folder, type Place } from "$lib/api/api";

  let {
    canPick = true,
    places,
    ask = true,
  }: {
    canPick?: boolean;
    /** Only these locations, in this order. */
    places?: Place[];
    /** Ask before moving files (Settings). Off during setup, where a chosen folder is used as it is. */
    ask?: boolean;
  } = $props();

  const labels: Record<Place, { name: string; hint: string }> = {
    roms: { name: "Games", hint: "Downloaded games" },
    saves: { name: "Saves", hint: "Save files and their backups" },
    emulators: { name: "Emulators", hint: "Installed emulators" },
    recomps: { name: "Ports", hint: "Installed recomps, decomp ports and other ports" },
    bios: { name: "BIOS", hint: "BIOS, firmware and keys, one folder per console" },
    shortcuts: { name: "Shortcuts", hint: "Game shortcuts for other front ends, one folder per console" },
  };

  /** One line in the list: a single location, or Ports and Emulators together. */
  type Row = { id: string; name: string; path: string; default_path: string; is_default: boolean; size: number; parts: Folder[] };
  /** Ports and emulators share one folder the player picks, each in its own subfolder. */
  const APPS: { place: Place; sub: string }[] = [
    { place: "recomps", sub: "Ports" },
    { place: "emulators", sub: "Emulators" },
  ];

  let folders = $state<Folder[]>([]);
  let error = $state("");
  let pending = $state<{ row: string; path: string | null } | null>(null);
  let kept = $state<{ row: string; files: string[] } | null>(null);
  let moving = $state<{ row: string; done: number; total: number } | null>(null);

  const sep = (path: string) => (path.includes("\\") && !path.includes("/") ? "\\" : "/");
  const parent = (path: string) => path.replace(/[\\/]+$/, "").replace(/[\\/][^\\/]*$/, "");
  const join = (root: string, name: string) => root.replace(/[\\/]+$/, "") + sep(root) + name;

  const rows = $derived.by(() => {
    const listed = places ? places.map((p) => folders.find((f) => f.place === p)).filter((f) => !!f) : folders;
    const apps = APPS.map((a) => listed.find((f) => f.place === a.place)).filter((f) => !!f);
    const out: Row[] = [];
    for (const f of listed) {
      if (apps.length === APPS.length && apps.includes(f)) {
        if (f !== apps[0]) continue; // the row goes where the first of the two was listed
        const roots = apps.map((a) => parent(a.path));
        out.push({
          id: "apps",
          name: "Ports and emulators",
          // Already together (or both default): the folder they share. Apart: each one's own.
          path: roots.every((r) => r === roots[0]) ? roots[0] : apps.map((a) => a.path).join("  ·  "),
          default_path: parent(apps[0].default_path),
          is_default: apps.every((a) => a.is_default),
          size: apps.reduce((n, a) => n + a.size, 0),
          parts: apps,
        });
      } else {
        out.push({ id: f.place, name: labels[f.place].name, path: f.path, default_path: f.default_path, is_default: f.is_default, size: f.size, parts: [f] });
      }
    }
    return out;
  });

  onMount(() => {
    api.storageFolders().then((f) => (folders = f)).catch((e) => (error = String(e)));
    return onMoveProgress((p) => {
      // Ports and emulators move one after the other: count both against their combined size.
      if (!moving) return;
      const row = rows.find((r) => r.id === moving!.row);
      if (!row) return;
      const before = row.parts.slice(0, row.parts.findIndex((f) => f.place === p.place)).reduce((n, f) => n + f.size, 0);
      moving = { row: row.id, done: before + p.done, total: row.size };
    });
  });

  function size(n: number) {
    if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
    if (n >= 1e6) return `${Math.round(n / 1e6)} MB`;
    if (n > 0) return `${Math.max(1, Math.round(n / 1e3))} KB`;
    return "Empty";
  }

  async function change(r: Row) {
    error = "";
    try {
      const path = await pickFolder(`Choose a folder for ${r.name.toLowerCase()}`);
      if (!path || path === r.path) return;
      if (ask && r.size > 0) pending = { row: r.id, path };
      else apply(r, path, false);
    } catch (e) {
      error = String(e);
    }
  }

  function reset(r: Row) {
    error = "";
    if (ask && r.size > 0) pending = { row: r.id, path: null };
    else apply(r, null, false);
  }

  /** Where each location of the row goes: ports and emulators into subfolders of the one picked. */
  function targets(r: Row, path: string | null): { place: Place; path: string | null }[] {
    if (r.id !== "apps") return [{ place: r.parts[0].place, path }];
    return APPS.map((a) => ({ place: a.place, path: path === null ? null : join(path, a.sub) }));
  }

  async function apply(r: Row, path: string | null, moveFiles: boolean) {
    pending = null;
    kept = null;
    moving = { row: r.id, done: 0, total: 0 };
    const left: string[] = [];
    try {
      for (const t of targets(r, path)) {
        const current = folders.find((f) => f.place === t.place);
        if (current && (t.path === null ? current.is_default : t.path === current.path)) continue;
        const change = await api.setStorageFolder(t.place, t.path, moveFiles);
        folders = change.folders;
        left.push(...change.kept);
      }
      if (left.length) kept = { row: r.id, files: left };
    } catch (e) {
      error = String(e);
    } finally {
      moving = null;
    }
  }

  const target = (r: Row, p: { path: string | null }) => p.path ?? r.default_path;
</script>

<div class="folders">
  {#each rows as f (f.id)}
    <div class="folder">
      <div class="info">
        <span class="name">{f.name}<span class="muted size">{size(f.size)}</span></span>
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

      {#if f.id === "apps"}
        <span class="muted small">{APPS.map((a) => a.sub).join(" and ")} each get a folder inside it</span>
      {/if}

      {#if pending?.row === f.id}
        <div class="confirm">
          <p>
            This folder holds {size(f.size)}. Move it to <strong>{target(f, pending)}</strong>? Nothing already in the new
            folder is replaced or deleted. Files are copied and checked before the old copy goes.
          </p>
          <div class="buttons">
            <button class="btn ghost small" onclick={() => (pending = null)}>Cancel</button>
            <button class="btn small" onclick={() => apply(f, pending!.path, false)}>Just switch</button>
            <button class="btn primary small" onclick={() => apply(f, pending!.path, true)}>Move files</button>
          </div>
        </div>
      {/if}

      {#if kept?.row === f.id}
        <p class="muted small note">
          {kept.files.length} file{kept.files.length === 1 ? "" : "s"} stayed in the old folder because the new one already
          had a file with the same name: {kept.files.slice(0, 3).join(", ")}{kept.files.length > 3 ? "…" : ""}
        </p>
      {/if}

      {#if moving?.row === f.id}
        <div class="progress" role="progressbar" aria-label="Moving {f.name}">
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
    border-radius: var(--radius-card);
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
    font-size: var(--font-caption);
    margin-left: 8px;
  }
  .path {
    font-size: var(--font-caption);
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
  .btn.small {
    padding: 6px 12px;
  }
  .confirm,
  .note,
  .progress,
  .folder > .muted.small {
    grid-column: 1 / -1;
  }
  .confirm p {
    margin: 4px 0 8px;
    font-size: var(--font-small);
  }
  .progress {
    height: 6px;
    border-radius: var(--radius-2xs);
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
