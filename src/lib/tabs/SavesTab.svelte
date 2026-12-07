<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    onSavesSynced,
    type ConflictPolicy,
    type SaveBackup,
    type SaveConflict,
    type SaveEntry,
    type SyncReport,
  } from "../api";
  import { lib } from "../state.svelte";

  let { query, source, targetGameId = null }: { query: string; source: "romm" | "local"; targetGameId?: string | null } = $props();

  let saves = $state<SaveEntry[]>([]);
  let backups = $state<SaveBackup[]>([]);
  let conflicts = $state<SaveConflict[]>([]);
  let policy = $state<ConflictPolicy>("keep_newest");
  let loading = $state(true);
  let syncing = $state(false);
  let busy = $state<string | null>(null);
  let error = $state("");
  let notice = $state("");

  const policyText: Record<ConflictPolicy, string> = {
    keep_newest: "Conflicts keep the newest save",
    keep_local: "Conflicts keep this device's save",
    keep_remote: "Conflicts keep RomM's save",
    ask: "You choose when both changed",
  };

  async function load() {
    try {
      const [s, b, cfg] = await Promise.all([api.listSaves(), api.listSaveBackups(), api.syncSettings()]);
      saves = s;
      backups = b;
      policy = cfg.conflict_policy;
      error = "";
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  function absorb(r: SyncReport) {
    // Newly asked conflicts replace older ones for the same file.
    const key = (c: SaveConflict) => c.game_id + "/" + c.file_name;
    const fresh = new Set(r.conflicts.map(key));
    conflicts = [...conflicts.filter((c) => !fresh.has(key(c))), ...r.conflicts];
    const moved = r.uploaded.length + r.downloaded.length;
    const parts = [];
    if (r.uploaded.length) parts.push(`${r.uploaded.length} sent to RomM`);
    if (r.downloaded.length) parts.push(`${r.downloaded.length} brought to this device`);
    const older = r.superseded?.length ?? 0;
    if (older) parts.push(`${older} older ${older === 1 ? "copy" : "copies"} moved to backups`);
    if (r.errors.length) parts.push(`${r.errors.length} failed: ${r.errors[0]}`);
    notice = parts.length ? parts.join(" · ") : moved === 0 && !r.conflicts.length ? "Everything is in sync" : "";
  }

  onMount(() => {
    // A returned game can have a RomM twin even while the library is showing a folder source.
    // Load the same save and conflict context for that game-scoped review.
    if (source === "romm" || targetGameId) load();
    else loading = false;
    return onSavesSynced((r) => {
      absorb(r);
      load();
    });
  });

  async function syncNow() {
    syncing = true;
    notice = "";
    try {
      if (targetGameId) await api.syncGameSaves(targetGameId);
      else await api.syncAllSaves();
    } catch (e) {
      notice = String(e);
    } finally {
      syncing = false;
      if (targetGameId && lib.savesGameToSync === targetGameId) lib.savesGameToSync = null;
    }
  }

  async function settle(c: SaveConflict, keep: "device" | "romm") {
    busy = c.game_id + c.file_name;
    try {
      conflicts = conflicts.filter((x) => x !== c);
      await api.resolveSaveConflict(c.game_id, c.file_name, keep);
      if (!conflicts.some((x) => x.game_id === c.game_id)) delete lib.saveIssues[c.game_id];
    } catch (e) {
      notice = String(e);
    } finally {
      busy = null;
    }
  }

  /** Plays with another emulator's copy of a game's save from now on. The current copy goes to
   * the backups on this device; RomM keeps both. */
  async function useSave(s: SaveEntry) {
    busy = s.game_id + s.file_name;
    try {
      await api.useSave(s.game_id, s.file_name);
      notice = `Now using ${s.file_name}`;
    } catch (e) {
      notice = String(e);
    } finally {
      busy = null;
    }
  }

  async function restore(b: SaveBackup) {
    busy = b.id;
    try {
      await api.restoreSaveBackup(b.id);
      notice = `Restored ${b.file_name}`;
    } catch (e) {
      notice = String(e);
    } finally {
      busy = null;
    }
  }

  const q = $derived(query.trim().toLowerCase());
  const shown = $derived(saves.filter((s) => s.game.toLowerCase().includes(q)));
  const shownBackups = $derived(backups.filter((b) => b.game.toLowerCase().includes(q)));
  const games = $derived(new Set(saves.map((s) => s.game_id)).size);

  function when(iso: string | number) {
    const d = typeof iso === "number" ? new Date(iso * 1000) : new Date(iso);
    const mins = Math.floor((Date.now() - d.getTime()) / 60_000);
    if (mins < 60) return `${Math.max(1, mins)} min ago`;
    if (mins < 60 * 24) return `${Math.floor(mins / 60)} h ago`;
    const days = Math.floor(mins / 1440);
    if (days < 30) return days === 1 ? "1 day ago" : `${days} days ago`;
    return d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
  }

  const kb = (n: number) => (n >= 1024 * 1024 ? `${(n / 1024 / 1024).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);
</script>

<div class="summary">
  <div class="stat">
    <span class="label">Saves on RomM</span>
    <strong>{loading ? "…" : saves.length}</strong>
    <span class="muted">{loading ? "" : `${games} games`}</span>
  </div>
  <div class="stat">
    <span class="label">Latest save</span>
    <strong>{saves[0] ? when(saves[0].updated_at) : "—"}</strong>
    <span class="muted">{saves[0]?.game ?? ""}</span>
  </div>
  <div class="stat">
    <span class="label">Sync</span>
    <strong>When a game closes</strong>
    <span class="muted">{policyText[policy]}</span>
  </div>
  <div class="stat">
    <span class="label">Backups on this device</span>
    <strong>{loading ? "…" : backups.length}</strong>
    <span class="muted">Taken before a save is replaced</span>
  </div>
</div>

{#if source !== "romm" && !targetGameId}
  <p class="muted note">Save sync needs a RomM server. Connect one in Settings to back up and sync your saves.</p>
{:else if error}
  <p class="error note">{error}</p>
{:else}
  <div class="bar">
    <span class="muted">{notice}</span>
    <button class="btn" onclick={syncNow} disabled={syncing}>{syncing ? "Syncing…" : targetGameId ? "Sync this game" : "Sync now"}</button>
  </div>

  {#if conflicts.length}
    <h3 class="section-title">Needs your choice</h3>
    <div class="rows">
      {#each conflicts as c (c.game_id + c.file_name)}
        <div class="row choice">
          <span class="game">
            <strong>{c.game}</strong>
            <span class="muted">{c.file_name} changed on this device and on RomM</span>
          </span>
          <button class="btn" disabled={busy !== null} onclick={() => settle(c, "device")}>
            Keep this device's <span class="muted">· {when(c.device_modified)}</span>
          </button>
          <button class="btn" disabled={busy !== null} onclick={() => settle(c, "romm")}>
            Keep RomM's <span class="muted">· {when(c.romm_modified)}</span>
          </button>
        </div>
      {/each}
    </div>
  {/if}

  {#if loading}
    <div class="rows">
      {#each Array(4) as _}<div class="row skeleton"></div>{/each}
    </div>
  {:else if saves.length === 0}
    <p class="muted note">No saves on RomM yet. They appear here after you play.</p>
  {:else}
    <div class="rows">
      {#each shown as s (s.game_id + s.file_name)}
        {#if s.choices > 1 && !s.in_use}
          <!-- Another emulator's copy of this game's save: the player can switch to it. -->
          <div class="row pick">
            <span class="game">
              <strong>{s.game}</strong>
              <span class="muted">{s.platform}{s.emulator ? ` · ${s.emulator}` : ""} · {when(s.updated_at)} · Not in use</span>
            </span>
            <span class="file muted">{s.file_name}</span>
            <span class="size muted">{kb(s.size)}</span>
            <button class="btn ghost" disabled={busy !== null} onclick={() => useSave(s)}>
              {busy === s.game_id + s.file_name ? "Switching…" : "Use this save"}
            </button>
          </div>
        {:else}
          <button class="row">
            <span class="game">
              <strong>{s.game}</strong>
              <span class="muted"
                >{s.platform}{s.emulator ? ` · ${s.emulator}` : ""}{#if s.choices > 1}{" · "}<em class="in-use">In use</em>{/if}</span
              >
            </span>
            <span class="file muted">{s.file_name}</span>
            <span class="size muted">{kb(s.size)}</span>
            <span class="when">{when(s.updated_at)}</span>
          </button>
        {/if}
      {/each}
    </div>
  {/if}

  {#if shownBackups.length}
    <h3 class="section-title">Backups</h3>
    <div class="rows">
      {#each shownBackups as b (b.id)}
        <div class="row">
          <span class="game">
            <strong>{b.game}</strong>
            <span class="muted">{b.origin === "device" ? "From this device" : "From RomM"}</span>
          </span>
          <span class="file muted">{b.file_name}</span>
          <span class="size muted">{when(b.created)}</span>
          <button class="btn ghost" disabled={busy !== null} onclick={() => restore(b)}>
            {busy === b.id ? "Restoring…" : "Restore"}
          </button>
        </div>
      {/each}
    </div>
  {/if}
{/if}

<style>
  .summary {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    margin-bottom: 24px;
  }
  @media (max-width: 760px) {
    .summary {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .stat {
    background: var(--surface);
    border-radius: var(--radius);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .label {
    font-size: 0.75rem;
    color: var(--muted);
  }
  .stat strong {
    font-size: 1.15rem;
  }
  .stat .muted {
    font-size: 0.8rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1.5fr) 80px 110px;
    gap: 16px;
    align-items: center;
    text-align: left;
    background: var(--surface);
    border: 2px solid transparent;
    border-radius: 12px;
    padding: 12px 16px;
  }
  .row:hover,
  .row:focus-visible {
    border-color: var(--accent);
    outline: none;
  }
  .row.pick .btn {
    white-space: nowrap;
    justify-self: end;
    padding-inline: 4px;
  }
  .in-use {
    color: var(--accent);
    font-style: normal;
  }
  .row.skeleton {
    height: 58px;
  }
  .game {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .game strong,
  .file {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .game .muted,
  .file,
  .size {
    font-size: 0.82rem;
  }
  .size,
  .when {
    text-align: right;
  }
  @media (max-width: 600px) {
    .row {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .file,
    .size {
      display: none;
    }
  }
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 12px;
    min-height: 40px;
  }
  .bar .muted {
    font-size: 0.85rem;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  h3 {
    margin: 24px 0 10px;
  }
  .row.choice {
    grid-template-columns: minmax(0, 1fr) auto auto;
  }
  @media (max-width: 600px) {
    .row.choice {
      grid-template-columns: 1fr 1fr;
    }
    .row.choice .game {
      grid-column: 1 / -1;
    }
    .row.choice .btn .muted {
      display: none;
    }
  }
  .note {
    padding: 40px 0;
    text-align: center;
  }
</style>
