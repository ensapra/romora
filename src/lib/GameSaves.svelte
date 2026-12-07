<script lang="ts">
  // A game's saves on RomM and its backups, in the game's info. The copy in use is outlined
  // like the way to play in Ways to play; picking another copy makes it the one in use.
  import { onMount } from "svelte";
  import { api, onSavesSynced, type Game, type SaveBackup, type SaveEntry } from "./api";
  import { saveSize, savedWhen } from "./saves";

  let { game }: { game: Game } = $props();

  let saves = $state<SaveEntry[]>([]);
  let backups = $state<SaveBackup[]>([]);
  let busy = $state<string | null>(null);
  let notice = $state("");

  async function load() {
    const [s, b] = await Promise.all([api.listSaves(), api.listSaveBackups()]);
    saves = s.filter((x) => x.game_id === game.id);
    backups = b.filter((x) => x.game_id === game.id);
  }

  $effect(() => {
    void game.id;
    load().catch((e) => (notice = String(e)));
  });
  onMount(() => onSavesSynced(() => void load().catch(() => {})));

  async function use(s: SaveEntry) {
    if (s.in_use || busy) return;
    busy = s.file_name;
    notice = "";
    try {
      await api.useSave(s.game_id, s.file_name);
      notice = `Now using ${s.file_name}`;
      await load();
    } catch (e) {
      notice = String(e);
    } finally {
      busy = null;
    }
  }

  async function restore(b: SaveBackup) {
    busy = b.id;
    notice = "";
    try {
      await api.restoreSaveBackup(b.id);
      notice = `Restored ${b.file_name}`;
      await load();
    } catch (e) {
      notice = String(e);
    } finally {
      busy = null;
    }
  }
</script>

{#if saves.length || backups.length}
  <section class="game-saves" aria-label="Saves">
    <h3 class="section-title">Saves</h3>
    {#if saves.length}
      <ul class="choices">
        {#each saves as s (s.file_name)}
          <li class:selected={s.in_use && s.choices > 1} aria-current={s.in_use ? "true" : undefined}>
            <button
              class="pick"
              aria-pressed={s.in_use}
              aria-label={s.in_use ? `${s.file_name}, in use` : `Use ${s.file_name}`}
              disabled={busy !== null}
              onclick={() => use(s)}
            >
              <span class="what">
                <strong>{s.file_name}</strong>
                <span class="muted"
                  >{s.emulator ? `${s.emulator} · ` : ""}{saveSize(s.size)} · {savedWhen(s.updated_at)}{#if s.in_use && s.choices > 1}{" · "}<em
                      class="in-use">In use</em
                    >{/if}{#if busy === s.file_name}{" · Switching…"}{/if}</span
                >
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if backups.length}
      <h4 class="sub">Backups</h4>
      <ul class="choices">
        {#each backups as b (b.id)}
          <li>
            <span class="what">
              <strong>{b.file_name}</strong>
              <span class="muted">{b.origin === "device" ? "From this device" : "From RomM"} · {saveSize(b.size)} · {savedWhen(b.created)}</span>
            </span>
            <button class="btn ghost" disabled={busy !== null} onclick={() => restore(b)}>{busy === b.id ? "Restoring…" : "Restore"}</button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if notice}<p class="muted small">{notice}</p>{/if}
  </section>
{/if}

<style>
  .game-saves {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  h3,
  .sub {
    margin: 0;
  }
  .sub {
    margin-top: 6px;
    font-size: 0.85rem;
    color: var(--muted);
    font-weight: 600;
  }
  .choices > li {
    min-height: 48px;
  }
  .what {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    text-align: left;
  }
  .what strong,
  .what .muted {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .what .muted {
    font-size: 0.85rem;
  }
  .in-use {
    color: var(--accent);
    font-style: normal;
  }
  .small {
    font-size: 0.85rem;
    margin: 0;
  }
</style>
