<script lang="ts">
  import MoreToggle from "$lib/ui/MoreToggle.svelte";
  // A game's saves on RomM and its backups, in the game's info. The copy in use is outlined
  // like the way to play in Ways to play; picking another copy makes it the one in use.
  import { onMount } from "svelte";
  import { api, onSavesSynced, pickSaveFile, type Game, type SaveBackup, type Playthrough, type SaveConflict, type SaveEntry } from "$lib/api/api";
  import { saveKind, saveName, saveSize, savedWhen } from "$lib/utils/saves";
  import { lib } from "$lib/state/state.svelte";
  import { isAndroid } from "$lib/platform/platform.svelte";

  let { game }: { game: Game } = $props();

  let saves = $state<SaveEntry[]>([]);
  let rommGameId = $state<string | null>(null);
  /** Null: this game's saves don't use playthroughs (no RomM, or a server before 5.5). */
  let plays = $state<Playthrough[] | null>(null);
  let playsChecked = $state(false);
  /** The port or emulator behind each save file, for the names shown. */
  let programs = $state<Record<string, string>>({});
  let channelError = $state("");
  let newName = $state("");
  let backups = $state<SaveBackup[]>([]);
  let showBackups = $state(false);
  let busy = $state<string | null>(null);
  let notice = $state("");
  /** Backups kept per save file (Settings › Saves); each format counts on its own. */
  let limit = $state(10);

  async function load() {
    rommGameId = null;
    const [s, b, cfg, remoteId] = await Promise.all([api.listSaves(game.id), api.listSaveBackups(game.id), api.syncSettings().catch(() => null), api.rommGameId(game.id).catch(() => null)]);
    rommGameId = remoteId;
    saves = s.filter((x) => x.game_id === game.id);
    backups = b.filter((x) => x.game_id === game.id);
    if (cfg) limit = cfg.backups_per_file;
    channelError = "";
    try { plays = await api.playthroughs(game.id); }
    catch (e) { plays = null; channelError = String(e); }
    playsChecked = true;
  }

  const named = (file: string, when: string | number) => saveName(programs[file], when);
  const about = (file: string, size: number) => [saveKind(file), saveSize(size)].filter(Boolean).join(" · ");

  /** Another playthrough's save comes in; this one's goes to the backups (it stays on RomM). */
  async function switchTo(run: () => Promise<unknown>, key: string, done: string) {
    busy = key;
    notice = "";
    try {
      await run();
      notice = done;
      await load();
      return true;
    } catch (e) {
      notice = String(e);
      await load().catch(() => {});
      return false;
    } finally {
      busy = null;
    }
  }
  const pickPlay = (p: Playthrough) => !p.active && !busy && switchTo(() => api.usePlaythrough(game.id, p.id), `play:${p.id}`, `Playing “${p.label}” now`);
  function startPlay() {
    const label = newName.trim();
    if (!label || busy) return;
    void switchTo(() => api.newPlaythrough(game.id, label), "play:new", `Created “${label}”. Saves stay here and upload to this channel after you play.`).then((ok) => { if (ok) newName = ""; });
  }

  /** One list of backups per save file, so each emulator's format keeps its own. */
  const backupLists = $derived.by(() => {
    const by = new Map<string, SaveBackup[]>();
    for (const b of [...backups].sort((x, y) => y.created - x.created)) by.set(b.file_name, [...(by.get(b.file_name) ?? []), b]);
    return [...by].map(([file, list]) => ({ file, ext: file.includes(".") ? file.slice(file.lastIndexOf(".") + 1) : "", list }));
  });
  const conflicts = $derived(lib.saveConflicts.filter((c) => c.game_id === game.id || c.game_id === rommGameId));

  async function settle(c: SaveConflict, keep: "device" | "romm") {
    busy = c.file_name;
    notice = "";
    try {
      await api.resolveSaveConflict(c.game_id, c.file_name, keep);
      lib.saveConflicts = lib.saveConflicts.filter((x) => x !== c);
      if (!lib.saveConflicts.some((x) => x.game_id === c.game_id)) delete lib.saveIssues[c.game_id];
      notice = keep === "device" ? "Kept this device's save" : "Kept RomM's save";
      await load();
    } catch (e) {
      notice = String(e);
    } finally {
      busy = null;
    }
  }

  $effect(() => {
    const id = game.id;
    const files = [...new Set([...saves, ...backups, ...conflicts, ...(plays ?? []).flatMap((p) => p.saves)].map((x) => x.file_name))];
    if (!files.length) return;
    let current = true;
    api.savePrograms(id, files).then((p) => { if (current) programs = p; }).catch(() => {});
    return () => { current = false; };
  });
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
      notice = `Now using ${named(s.file_name, s.updated_at)}`;
      await load();
    } catch (e) {
      notice = String(e);
    } finally {
      busy = null;
    }
  }

  /** Importing reads a file by path, which Android's picker doesn't give. */
  const canImport = !isAndroid();

  /** A save from another device or emulator becomes this game's save; the old one is backed up. */
  async function importSave() {
    notice = "";
    try {
      const path = await pickSaveFile();
      if (!path) return;
      busy = "import";
      await api.importSave(game.id, path);
      notice = "Imported. The save you had is in the backups.";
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
      await api.restoreSaveBackup(b.id, game.id);
      notice = `Restored ${named(b.file_name, b.created)}`;
      await load();
    } catch (e) {
      notice = String(e);
    } finally {
      busy = null;
    }
  }
</script>

{#if saves.length || backups.length || conflicts.length || canImport || plays}
  <section class="game-saves" aria-label="Saves">
    <h3 class="section-title">Saves<span class="section-tags">
      {#if canImport}<button class="pane-more" disabled={busy !== null} onclick={importSave} title="Use a save file from another device or emulator">{busy === "import" ? "Importing…" : "Import"}</button>{/if}
    </span></h3>
    {#each conflicts as c (c.file_name)}
      <!-- Both copies changed and the player chose to decide: the older one goes to the backups. -->
      <div class="conflict" role="group" aria-label="{named(c.file_name, c.device_modified)} changed on this device and on RomM">
        <span class="what">
          <strong title={c.file_name}>{named(c.file_name, c.device_modified)}</strong>
          <span class="muted">Changed on this device and on RomM. The one you don't keep goes to the backups.</span>
        </span>
        <span class="keep">
          <button class="btn" disabled={busy !== null} onclick={() => settle(c, "device")}>This device's <span class="muted">· {savedWhen(c.device_modified)}</span></button>
          <button class="btn" disabled={busy !== null} onclick={() => settle(c, "romm")}>RomM's <span class="muted">· {savedWhen(c.romm_modified)}</span></button>
        </span>
      </div>
    {/each}
    {#if plays}
      <h4 class="sub">Channels <span class="count" title="Each channel keeps its own save history on RomM">{plays.length}</span></h4>
      <ul class="choices" aria-label="Channels">
        {#each plays as p (p.id || p.label)}
          <li class="channel-choice" class:selected={p.active}>
            <button class="pick" aria-pressed={p.active} aria-label={p.active ? `${p.label}, playing` : `Play ${p.label}`} disabled={busy !== null} onclick={() => pickPlay(p)}>
              <span class="what">
                <strong>{p.label}</strong>
                <span class="muted"
                  >{p.saved_at ? `Saved ${savedWhen(p.saved_at)}` : "No save yet"}{p.versions ? ` · ${p.versions} ${p.versions === 1 ? "version" : "versions"}` : ""}{#if p.active}{" · "}<em class="in-use">Playing</em>{/if}{#if busy === `play:${p.id}`}{" · Switching…"}{/if}</span
                >
              </span>
            </button>
            {#if p.saves.length}
              <ul class="channel-saves" aria-label={`${p.label} saves`}>
                {#each p.saves as s (s.id)}
                  <li><span class="what"><strong title={s.file_name}>{named(s.file_name, s.updated_at)}</strong><span class="muted">{about(s.file_name, s.size)} · {savedWhen(s.updated_at)}{s.current ? " · Current" : " · Previous save"}</span></span></li>
                {/each}
              </ul>
            {/if}
          </li>
        {/each}
      </ul>
      <p class="muted small">Choose a channel, then Play. Your save uploads to that channel after playing.</p>
      <form class="new-play" onsubmit={(e) => (e.preventDefault(), startPlay())}>
        <input class="field" maxlength="50" placeholder="New channel name" aria-label="New channel name" bind:value={newName} />
        <button class="btn" type="submit" disabled={!newName.trim() || busy !== null}>{busy === "play:new" ? "Creating…" : "Create channel"}</button>
      </form>
    {/if}
    {#if channelError}<p class="muted small">Channels could not load: {channelError}</p>
    {:else if playsChecked && !plays}<p class="muted small">Channels need a matching game with a ROM file on a RomM server that supports channels. Local saves and backups remain available.</p>{/if}
    {#if saves.length}
      <h4 class="sub">On this device</h4>
      <ul class="choices">
        {#each saves as s (s.file_name)}
          <li class:selected={s.in_use && s.choices > 1} aria-current={s.in_use ? "true" : undefined}>
            <button
              class="pick"
              aria-pressed={s.in_use}
              title={`${s.in_use ? "The next start uses this save" : "Use this save at the next start"}\nFile: ${s.file_name}`}
              aria-label={s.in_use ? `${named(s.file_name, s.updated_at)} ${saveKind(s.file_name)}, in use` : `Use ${named(s.file_name, s.updated_at)} ${saveKind(s.file_name)}`}
              disabled={busy !== null}
              onclick={() => use(s)}
            >
              <span class="what">
                <strong>{named(s.file_name, s.updated_at)}</strong>
                <span class="muted"
                  >{about(s.file_name, s.size)} · {savedWhen(s.updated_at)}{#if s.in_use && s.choices > 1}{" · "}<em
                      class="in-use">In use</em
                    >{/if}{#if busy === s.file_name}{" · Switching…"}{/if}</span
                >
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <!-- Backups stay hidden until asked for. -->
    {#if backups.length}
      <MoreToggle open={showBackups} hidden={backups.length} what="backups" onToggle={() => (showBackups = !showBackups)} />
    {/if}
    {#each showBackups ? backupLists : [] as g (g.file)}
      <h4 class="sub">Backups{g.ext ? ` · .${g.ext}` : ""} <span class="count" title={`Up to ${limit} backups per file in each local backup folder; server history is kept separately`}>{g.list.length}</span></h4>
      <ul class="choices">
        {#each g.list as b (b.id)}
          <li>
            <span class="what">
              <strong title={b.file_name}>{named(b.file_name, b.created)}</strong>
              <span class="muted">{b.origin === "device" ? "From this device" : "From RomM"} · {saveSize(b.size)} · {savedWhen(b.created)}</span>
            </span>
            <button class="btn ghost" disabled={busy !== null} onclick={() => restore(b)}>{busy === b.id ? "Restoring…" : "Restore"}</button>
          </li>
        {/each}
      </ul>
    {/each}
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
    font-size: var(--font-small);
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
    font-size: var(--font-small);
  }
  .sub .count {
    font-weight: 500;
    margin-left: 4px;
  }
  .choices > li.channel-choice { display: flex; flex-direction: column; align-items: stretch; }
  .channel-saves { list-style: none; margin: 0; padding: 0 12px 8px; max-height: 240px; overflow-y: auto; }
  .channel-saves li { padding: 6px 0; }
  .new-play {
    display: flex;
    gap: 8px;
  }
  .new-play .field {
    flex: 1;
    min-width: 0;
  }
  .conflict {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
    padding: 10px 12px;
    border-radius: var(--radius-card);
    border: 1px solid color-mix(in srgb, var(--step-setup) 45%, transparent);
    background: color-mix(in srgb, var(--step-setup) 10%, var(--surface));
  }
  .conflict .keep {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .in-use {
    color: var(--accent);
    font-style: normal;
  }
</style>
