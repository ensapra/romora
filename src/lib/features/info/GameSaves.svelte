<script lang="ts">
  // A game's saves in its info, the same for every game: a card per playthrough (a
  // RomM channel, or just this device when the game has none). Clicking a row uses it; its arrow
  // drops down its saves, and a branch from the playthrough's dot points at the save it plays. Conflicts are asked about at Play.
  import { onMount, untrack } from "svelte";
  import { api, onSavesSynced, pickSaveFile, type Game, type Playthrough, type SaveBackup, type SaveEntry } from "$lib/api/api";
  import { formatBytes as saveSize, timeAgo as savedWhen } from "$lib/utils/format";
  import { saveKind, saveName } from "$lib/utils/saves";
  import { controls } from "$lib/input/controls.svelte";
  import { isAndroid } from "$lib/platform/platform.svelte";
  import Icon from "$lib/ui/Icon.svelte";

  let { game }: { game: Game } = $props();
  /** What everything here follows: the game itself is a new object after every reload of the library,
   * which must not start the list, or a half-typed name, over. */
  const gameId = $derived(game.id);

  let saves = $state<SaveEntry[]>([]);
  let backups = $state<SaveBackup[]>([]);
  /** Null: this game's saves don't use playthroughs (no RomM, or a server before 5.5). */
  let plays = $state<Playthrough[] | null>(null);
  /** Why RomM's playthroughs couldn't be read last time; `plays` keeps the last good list. */
  let playsProblem = $state("");
  /** The port or emulator behind each save file, for the names shown. */
  let programs = $state<Record<string, string>>({});
  /** The playthroughs dropped down, by row key. */
  let open = $state<Record<string, boolean>>({});
  let adding = $state(false);
  let busy = $state<string | null>(null);
  let notice = $state("");
  let newName = $state("");

  /** Counts the loads, so only the newest one counts: a slow answer from before a switch (or
   * for the game shown before this one) must not put the old playthrough back. */
  let asked = 0;
  async function load() {
    const id = gameId;
    const mine = ++asked;
    const latest = () => mine === asked && id === gameId;
    const listed = api.playthroughs(id).then((list) => ({ list, problem: "" }), (e) => ({ list: null, problem: String(e) }));
    const [s, b] = await Promise.all([api.listSaves(id), api.listSaveBackups(id)]);
    if (!latest()) return;
    saves = s.filter((x) => x.game_id === id);
    backups = b.filter((x) => x.game_id === id);
    const got = await listed;
    if (!latest()) return;
    playsProblem = got.problem;
    if (!got.problem) plays = got.list;
  }
  /** Another game's saves are never shown while this one's load. */
  function clear() {
    saves = [];
    backups = [];
    plays = null;
    playsProblem = "";
    open = {};
    adding = false;
    newName = "";
    notice = "";
  }

  const named = (file: string, when: string | number) => saveName(programs[file], when);
  const secs = (t: string | number) => (typeof t === "number" ? t : Date.parse(t) / 1000);

  /** When each save was made, by its content: the oldest copy's time. Picking a save copies it
   * and backs up the one it replaced, which gives both copies a new time; this one never moves. */
  const madeAt = $derived.by(() => {
    const at = new Map<string, number>();
    const seen = (content: string | undefined, t: number) => content && at.set(content, Math.min(at.get(content) ?? t, t));
    for (const s of saves) seen(s.content, s.saved_at ?? secs(s.updated_at));
    for (const b of backups) seen(b.content, b.saved_at ?? b.created);
    return at;
  });
  const saveAt = (s: SaveEntry) => (s.content && madeAt.get(s.content)) || s.saved_at || secs(s.updated_at);
  const backupAt = (b: SaveBackup) => (b.content && madeAt.get(b.content)) || b.saved_at || b.created;

  type Choice = { key: string; title: string; detail: string; at: number; current?: boolean; pick: () => Promise<unknown>; done: string };
  /** The channel's saves to pick from, newest made first: the one in use, this device's other
   * saves and the backups. Picking one only moves the mark, never the order. A backup that holds
   * the same save as a file here, or as a newer backup, is listed once. */
  const list = $derived.by<Choice[]>(() => {
    const list: Choice[] = [];
    const shown = new Set<string>();
    for (const s of saves) {
      if (s.content) shown.add(s.content);
      const at = saveAt(s);
      list.push({
        current: s.in_use,
        key: `save:${s.file_name}`,
        title: named(s.file_name, at),
        detail: [savedWhen(at), "On this device", saveKind(s.file_name), saveSize(s.size)].filter(Boolean).join(" · "),
        at,
        pick: () => api.useSave(s.game_id, s.file_name),
        done: `Now using ${named(s.file_name, at)}`,
      });
    }
    for (const b of backups) {
      if (b.content && shown.has(b.content)) continue;
      if (b.content) shown.add(b.content);
      const at = backupAt(b);
      list.push({
        key: `backup:${b.id}`,
        title: named(b.file_name, at),
        detail: [savedWhen(at), `Backup from ${b.origin === "device" ? "this device" : "RomM"}`, saveKind(b.file_name), saveSize(b.size)].filter(Boolean).join(" · "),
        at,
        pick: () => api.restoreSaveBackup(b.id, gameId),
        done: `Restored ${named(b.file_name, at)}. The save you had is in the backups.`,
      });
    }
    // Ties keep a fixed order, so nothing swaps places either.
    return list.sort((a, b) => b.at - a.at || a.key.localeCompare(b.key));
  });

  /** When the save in use was made, as its own line says. RomM's time for the played playthrough
   * is when it was uploaded, which can be hours later. */
  const lastSave = $derived(list.find((o) => o.current)?.at ?? null);

  async function run(key: string, act: () => Promise<unknown>, done: string) {
    if (busy) return false;
    busy = key;
    notice = "";
    try {
      await act();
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

  const switchPlay = (p: Playthrough) => !p.active && run(`play:${p.id}`, () => api.usePlaythrough(gameId, p.id), `Playing “${p.label}” now`);

  type Row = { key: string; label: string; at: number | null; active: boolean; play: Playthrough | null; saves: Choice[] };
  /** One row per playthrough, always in the same order: switching only moves the mark. The played
   * one lists this device's saves and backups; another lists its saves on RomM, which it starts
   * from when picked. */
  const rows = $derived.by<Row[]>(() => {
    if (!plays) return [{ key: "device", label: "This device", at: lastSave, active: true, play: null, saves: list }];
    return plays.map<Row>((p) => ({
      key: p.id || p.label,
      label: p.label,
      at: (p.active ? lastSave : null) ?? p.saved_at,
      active: p.active,
      play: p,
      saves: p.active
        ? list
        : [...p.saves]
            .sort((a, b) => secs(b.updated_at) - secs(a.updated_at))
            .map((s) => ({
              key: `romm:${s.id}`,
              title: named(s.file_name, s.updated_at),
              detail: [savedWhen(s.updated_at), "On RomM", saveKind(s.file_name), saveSize(s.size)].filter(Boolean).join(" · "),
              at: secs(s.updated_at),
              current: s.current,
              pick: async () => {},
              done: "",
            })),
    }));
  });

  function stopAdding() {
    adding = false;
    newName = "";
  }
  function startPlay() {
    const label = newName.trim();
    if (label) void run("play:new", () => api.newPlaythrough(gameId, label), `Playing “${label}” now`).then((ok) => ok && stopAdding());
  }

  /** Importing reads a file by path, which Android's picker doesn't give. */
  const canImport = !isAndroid();

  /** A save from another device or emulator becomes this game's save; the old one is backed up. */
  async function importSave() {
    notice = "";
    let path: string | null;
    try {
      path = await pickSaveFile();
    } catch (e) {
      notice = String(e);
      return;
    }
    if (path) await run("import", () => api.importSave(gameId, path!), "Imported. The save you had is in the backups.");
  }

  $effect(() => {
    const id = gameId;
    const files = [...new Set([...saves, ...backups, ...(plays ?? []).flatMap((p) => p.saves)].map((x) => x.file_name))];
    if (!files.length) return;
    let current = true;
    api.savePrograms(id, files).then((p) => { if (current) programs = p; }).catch(() => {});
    return () => { current = false; };
  });
  $effect(() => {
    void gameId;
    untrack(clear);
    load().catch((e) => (notice = String(e)));
  });
  onMount(() => onSavesSynced(() => void load().catch(() => {})));

  /** How often an open game info asks RomM for saves uploaded elsewhere. RomM doesn't announce
   * uploads, so Romora asks; each look only lists the saves, a download happens on a change. */
  const REFRESH_MS = 30_000;
  let refreshing = false;
  /** The first look on RomM for the game shown is running, so an empty list isn't the answer yet. */
  let looking = $state(false);
  let lookedFor = "";
  /** A game whose look was asked for during another one; it runs next. */
  let queued: string | null = null;
  /** Syncs the game's saves with RomM, so a newer one from another device (or from this one
   * after an Android game closed) shows up and is used. Quiet: a failure shows on the game. */
  async function refresh(id: string) {
    if (busy || document.hidden) return;
    if (refreshing) {
      queued = id;
      return;
    }
    refreshing = true;
    looking = id === gameId && lookedFor !== id;
    try {
      await api.refreshSaves(id);
      if (id === gameId) await load();
    } catch {
      // RomM unreachable or signed out: the next look tries again; Play asks if it still fails.
    } finally {
      refreshing = false;
      looking = false;
      lookedFor = id;
      const next = queued;
      queued = null;
      if (next && next === gameId) void refresh(next);
    }
  }
  // Once when the info opens (or shows another game), then every REFRESH_MS while it is on
  // screen, and when Romora comes back to the front (after a game, or from another app).
  $effect(() => {
    const id = gameId;
    untrack(() => void refresh(id));
    const timer = setInterval(() => void refresh(id), REFRESH_MS);
    const back = () => !document.hidden && void refresh(id);
    document.addEventListener("visibilitychange", back);
    window.addEventListener("focus", back);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", back);
      window.removeEventListener("focus", back);
    };
  });
</script>

<section class="game-saves" aria-label="Saves">
  <h3 class="section-title">Saves<span class="section-tags">
    {#if canImport}<button class="pane-more" disabled={busy !== null} onclick={importSave} title="Use a save file from another device or emulator">{busy === "import" ? "Importing…" : "Import"}</button>{/if}
  </span></h3>

  <ul class="plays" aria-label="Playthroughs">
    {#each rows as r (r.key)}
      {@const shown = !!open[r.key]}
      {@const pointed = r.saves.some((o) => o.current)}
      <li class="play" class:active={r.active} aria-label={r.label}>
        <div class="head" class:linked={shown && pointed}>
          <span class="dot" class:on={r.active} aria-hidden="true"></span>
          <button class="row" aria-label={r.active ? `${r.label}, in use` : `Use ${r.label}`} aria-pressed={r.active} disabled={busy !== null || r.active} onclick={() => r.play && switchPlay(r.play)}>
            <span class="what">
              <strong>{r.label}</strong>
              <span class="muted">{r.at ? `Last save ${savedWhen(r.at)}` : looking ? "Looking on RomM…" : "No save yet"}</span>
            </span>
            <span class="state" class:on={r.active}>{r.play && busy === `play:${r.play.id}` ? "Switching…" : r.active ? "In use" : "Use"}</span>
          </button>
          <button class="chevron" class:flip={shown} aria-expanded={shown} aria-label={shown ? `Hide saves of ${r.label}` : `Show saves of ${r.label}`} disabled={!r.saves.length} onclick={() => (open[r.key] = !shown)}><Icon name="expand" size="16px" /></button>
        </div>
        {#if r.play?.problem}<p class="problem muted small">Couldn't read its saves on RomM: {r.play.problem}</p>{/if}
        {#if shown}
          {@const at = r.saves.findIndex((o) => o.current)}
          <ul class="saves" class:muted-branch={!r.active} aria-label={`Saves of ${r.label}`}>
            {#each r.saves as o, i (o.key)}
              <li class:current={o.current} class:above={i < at}>
                <span class="dot" class:on={o.current && r.active} class:mark={o.current && !r.active} aria-hidden="true"></span>
                {#if r.active}
                  <button class="pick" aria-label={o.current ? `${o.title}, in use` : `Use ${o.title}`} aria-pressed={!!o.current} disabled={busy !== null || o.current} onclick={() => run(o.key, o.pick, o.done)}>
                    <span class="what"><strong>{o.title}</strong><span class="muted">{o.detail}</span></span>
                    {#if busy === o.key}<span class="state">Switching…</span>{/if}
                  </button>
                {:else}
                  {@const p = r.play}
                  <button class="pick" aria-label={o.current ? `Use ${r.label}, from ${o.title}` : o.title} disabled={busy !== null || !o.current} onclick={() => p && switchPlay(p)}>
                    <span class="what"><strong>{o.title}</strong><span class="muted">{o.detail}</span></span>
                  </button>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
  </ul>
  {#if playsProblem}<p class="error small" role="alert">Couldn't read the playthroughs on RomM: {playsProblem}</p>{/if}
  {#if plays}
    <div class="foot">
      {#if adding}
        <form class="new-play" use:controls={{ back: { label: "Cancel", run: stopAdding } }} onsubmit={(e) => (e.preventDefault(), startPlay())}>
          <!-- svelte-ignore a11y_autofocus -->
          <input class="field" maxlength="50" placeholder="Name" aria-label="New playthrough name" autofocus bind:value={newName} />
          <button class="btn compact-btn" type="submit" disabled={!newName.trim() || busy !== null}>{busy === "play:new" ? "Creating…" : "Create"}</button>
        </form>
      {:else}
        <button class="pane-more add" disabled={busy !== null} onclick={() => (adding = true)}>+ New playthrough</button>
      {/if}
    </div>
  {/if}
  {#if notice}<p class="muted small" role="status">{notice}</p>{/if}
</section>

<style>
  .game-saves {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h3 {
    margin: 0;
  }
  /* A card per playthrough, the one in use outlined. --x is the playthrough's dot centre, --sx
     its saves' one. */
  .plays,
  .saves {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .plays {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .play {
    --dot: 10px;
    --x: 11px;
    --sx: 33px;
    --branch: var(--accent);
    padding: 4px 10px;
    border-radius: var(--radius-card);
    background: var(--surface-2);
    outline: 2px solid transparent;
    outline-offset: -2px;
  }
  .play.active {
    outline-color: var(--accent);
  }
  .head,
  .saves li {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .head {
    padding: 6px 0;
    border-radius: var(--radius-sm);
  }
  .dot {
    flex: none;
    width: var(--dot);
    height: var(--dot);
    margin-left: calc(var(--x) - var(--dot) / 2);
    border-radius: 50%;
    border: 2px solid var(--muted);
    background: var(--surface-2);
    position: relative;
    z-index: 1;
  }
  .dot.on {
    border-color: var(--accent);
    background: var(--accent);
  }
  .dot.mark {
    background: var(--muted);
  }
  .saves .dot {
    margin-left: calc(var(--sx) - var(--dot) / 2);
  }
  .row,
  .pick {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: 1;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
  }
  .row:disabled,
  .pick:disabled {
    opacity: 1;
  }
  .pick {
    padding: 6px 0 6px 4px;
  }
  .what {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    text-align: left;
  }
  .what strong {
    font-size: var(--font-body-sm);
  }
  .what .muted {
    font-size: var(--font-small);
  }
  .what > * {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .state {
    flex: none;
    font-size: var(--font-small);
    color: var(--muted);
  }
  .state.on {
    color: var(--accent);
    font-weight: 600;
  }
  .row:not(:disabled):hover .state,
  .row:focus-visible .state {
    color: var(--accent);
  }
  .chevron {
    flex: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
  }
  .chevron:disabled {
    visibility: hidden;
  }
  .chevron > :global(.icon) {
    transition: transform var(--duration-fast);
  }
  .chevron.flip > :global(.icon) {
    transform: rotate(180deg);
  }
  .chevron:hover:not(:disabled),
  .chevron:focus-visible {
    color: var(--text);
    background: var(--surface);
  }
  .head:hover:has(.row:not(:disabled)),
  .saves li:hover:has(button.pick:not(:disabled)) {
    background: var(--surface);
    border-radius: var(--radius-sm);
  }

  .problem {
    margin: 0 0 6px calc(var(--x) + 12px);
  }
  /* A finger needs more room than a mouse. */
  @media (max-width: 600px), (pointer: coarse) {
    .chevron {
      width: 40px;
      height: 40px;
    }
    .row,
    .pick,
    .new-play > * {
      min-height: 40px;
    }
  }

  /* The branch: out of the bottom of the playthrough's dot, down and into the save it plays.
     Green for the playthrough in use, grey for the others. The saves share a grey rail. */
  .muted-branch,
  .play:not(.active) .head {
    --branch: var(--muted);
  }
  .head.linked::after,
  .saves li.above::before,
  .saves li.current::before {
    content: "";
    position: absolute;
    left: calc(var(--x) - 1px);
    width: 2px;
    background: var(--branch);
  }
  .head.linked::after {
    top: 50%;
    bottom: 0;
  }
  .saves li.above::before {
    top: 0;
    bottom: 0;
  }
  .saves li.current::before {
    top: 0;
    height: calc(50% + 1px);
    width: calc(var(--sx) - var(--x));
    border: 2px solid var(--branch);
    border-top: 0;
    border-right: 0;
    border-bottom-left-radius: 8px;
    background: none;
  }
  .saves li::after {
    content: "";
    position: absolute;
    left: calc(var(--sx) - 1px);
    top: 0;
    bottom: 0;
    width: 2px;
    background: var(--line);
  }
  .saves li:first-child::after {
    top: 50%;
  }
  .saves li:last-child::after {
    bottom: 50%;
  }
  .saves {
    padding-bottom: 6px;
  }

  .foot {
    display: flex;
    justify-content: flex-end;
  }
  .new-play {
    display: flex;
    gap: 6px;
  }
  .new-play .field {
    width: 180px;
    padding: 4px 10px;
  }
</style>
