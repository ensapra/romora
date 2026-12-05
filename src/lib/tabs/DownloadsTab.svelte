<script lang="ts">
  import { api, type DownloadJob, type Step } from "../api";
  import { art, coverSrc } from "../artwork.svelte";
  import { cancelDownload, lib, pauseDownload, resumeDownload } from "../state.svelte";

  let { query }: { query: string } = $props();

  /** Id of the row whose Cancel was pressed once and now asks to confirm. */
  let confirming = $state<string | null>(null);

  const stepLabel: Record<Step, string> = {
    download: "Download",
    verify: "Verify",
    extract: "Unpack",
    install: "Install",
  };
  const kindLabel = { game: "Game", emulator: "Emulator", recomp: "Recomp" } as const;

  const q = $derived(query.trim().toLowerCase());
  const matches = (j: DownloadJob) => !q || j.title.toLowerCase().includes(q) || j.subtitle.toLowerCase().includes(q);
  const active = $derived(lib.jobs.filter((j) => j.status !== "done" && matches(j)));
  const finished = $derived(
    lib.jobs.filter((j) => j.status === "done" && matches(j)).sort((a, b) => (b.finished ?? 0) - (a.finished ?? 0)),
  );

  const running = $derived(lib.jobs.filter((j) => j.status === "running"));
  const waiting = $derived(lib.jobs.filter((j) => j.status === "queued" || j.status === "paused"));
  const speed = $derived(running.reduce((n, j) => n + j.speed, 0));
  const remaining = $derived(
    lib.jobs
      .filter((j) => j.status === "running" || j.status === "queued")
      .reduce((n, j) => n + Math.max(0, j.total - j.received), 0),
  );
  const canPause = $derived(lib.jobs.some((j) => j.status === "running" || j.status === "queued"));
  const canResume = $derived(lib.jobs.some((j) => j.status === "paused" || j.status === "failed"));

  function bytes(n: number) {
    if (n >= 1024 ** 3) return `${(n / 1024 ** 3).toFixed(2)} GB`;
    if (n >= 1024 ** 2) return `${(n / 1024 ** 2).toFixed(1)} MB`;
    return `${Math.max(0, Math.round(n / 1024))} KB`;
  }

  function duration(secs: number | null) {
    if (secs === null || !isFinite(secs)) return "—";
    if (secs < 60) return `${Math.max(1, Math.round(secs))} s`;
    const mins = Math.round(secs / 60);
    if (mins < 60) return `${mins} min`;
    return `${Math.floor(mins / 60)} h ${mins % 60} min`;
  }

  function finishAt(secs: number | null) {
    if (secs === null) return "";
    const at = new Date(Date.now() + secs * 1000);
    return `Done around ${at.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}`;
  }

  function ago(unix: number | null) {
    if (!unix) return "";
    const mins = Math.floor((Date.now() / 1000 - unix) / 60);
    if (mins < 1) return "just now";
    if (mins < 60) return `${mins} min ago`;
    if (mins < 60 * 24) return `${Math.floor(mins / 60)} h ago`;
    return new Date(unix * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short" });
  }

  const pct = (j: DownloadJob) => (j.total > 0 ? Math.min(1, j.received / j.total) : 0);
  const overallEta = $derived(speed > 0 ? remaining / speed : null);

  function detail(j: DownloadJob) {
    if (j.status === "failed") return j.error ?? "Failed";
    const size = j.total > 0 ? `${bytes(j.received)} of ${bytes(j.total)}` : bytes(j.received);
    if (j.status === "queued") return `Waiting · ${size}`;
    if (j.status === "paused") return `Paused · ${size}`;
    if (j.step !== "download") return `${stepLabel[j.step]}ing…`;
    return j.speed > 0 ? `${size} · ${bytes(j.speed)}/s · ${duration(j.eta)} left` : `${size} · starting…`;
  }

  /** Artwork fetched for games whose cover was not cached yet. */
  let covers = $state<Record<string, string | null>>({});
  let coversVersion = art.version;

  $effect(() => {
    // Artwork settings or the cache changed: look up the covers again.
    if (art.version !== coversVersion) {
      coversVersion = art.version;
      covers = {};
    }
    for (const j of lib.jobs) {
      if (j.kind !== "game" || j.id in covers) continue;
      const g = lib.games.find((x) => x.id === j.id);
      if (!g || g.cover || !g.has_cover) continue;
      covers[j.id] = null;
      api.gameCover(j.id, "small").then((c) => (covers[j.id] = coverSrc(c))).catch(() => {});
    }
  });

  function cover(j: DownloadJob) {
    return coverSrc(lib.games.find((g) => g.id === j.id)?.cover ?? null) ?? covers[j.id] ?? null;
  }

  function cancel(j: DownloadJob) {
    if (confirming !== j.id) {
      confirming = j.id;
      return;
    }
    confirming = null;
    cancelDownload(j.id);
  }

  const stepState = (j: DownloadJob, s: Step) => {
    const at = j.steps.indexOf(j.step);
    const i = j.steps.indexOf(s);
    return i < at ? "done" : i === at && j.status === "running" ? "now" : "";
  };
</script>

<div class="summary">
  <div class="stat">
    <span class="label">Speed</span>
    <strong>{running.length ? `${bytes(speed)}/s` : "—"}</strong>
    <span class="muted">{running.length ? `${running.length} downloading` : "Nothing downloading"}</span>
  </div>
  <div class="stat">
    <span class="label">Time left</span>
    <strong>{running.length ? duration(overallEta) : "—"}</strong>
    <span class="muted">{running.length ? finishAt(overallEta) : ""}</span>
  </div>
  <div class="stat">
    <span class="label">Left to download</span>
    <strong>{remaining > 0 ? bytes(remaining) : "—"}</strong>
    <span class="muted">{waiting.length ? `${waiting.length} waiting or paused` : "Queue is empty"}</span>
  </div>
  <div class="stat actions">
    <button class="btn" disabled={!canPause} onclick={() => api.pauseAllDownloads()}>Pause all</button>
    <button class="btn" disabled={!canResume} onclick={() => api.resumeAllDownloads()}>Resume all</button>
  </div>
</div>

{#if active.length === 0 && finished.length === 0}
  <div class="empty">
    <svg viewBox="0 0 24 24"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
    <p><strong>{q ? `Nothing matches “${query}”` : "No downloads"}</strong></p>
    <p class="muted">Games from your Library and recomps or emulators from the Store show up here. Closing Romora mid download is fine: it carries on next time.</p>
  </div>
{/if}

{#if active.length}
  <h3 class="section-title">In progress <span class="count">{active.length}</span></h3>
  <div class="rows">
    {#each active as j (j.id)}
      {@const art = cover(j)}
      <div class="row" class:failed={j.status === "failed"} class:paused={j.status === "paused"}>
        <span class="thumb" class:app={j.kind !== "game"}>
          {#if art}<img src={art} alt="" />{:else}{j.title.slice(0, 1)}{/if}
        </span>
        <div class="body">
          <div class="head">
            <strong class="title">{j.title}</strong>
            <span class="muted sub">{kindLabel[j.kind]}{j.subtitle ? ` · ${j.subtitle}` : ""}</span>
          </div>
          <div class="track" role="progressbar" aria-label="{j.title} progress" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct(j) * 100)}>
            <span style="width: {pct(j) * 100}%"></span>
          </div>
          <div class="foot">
            <span class="detail" class:error={j.status === "failed"}>{detail(j)}</span>
            {#if j.steps.length > 1}
              <ol class="steps" aria-label="Steps">
                {#each j.steps as s (s)}
                  <li class={stepState(j, s)}>{stepLabel[s]}</li>
                {/each}
              </ol>
            {/if}
          </div>
        </div>
        <div class="buttons">
          {#if j.status === "failed"}
            <button class="btn small primary" onclick={() => resumeDownload(j.id)}>Retry</button>
          {:else if j.status === "paused"}
            <button class="btn small primary" onclick={() => resumeDownload(j.id)}>Resume</button>
          {:else}
            <button class="btn small" onclick={() => pauseDownload(j.id)} disabled={j.status === "running" && j.step !== "download"}>Pause</button>
          {/if}
          <button
            class="btn small"
            class:danger={confirming === j.id}
            onclick={() => cancel(j)}
            onblur={() => confirming === j.id && (confirming = null)}
          >
            {confirming === j.id ? "Delete download?" : "Cancel"}
          </button>
        </div>
      </div>
    {/each}
  </div>
{/if}

{#if finished.length}
  <div class="section-bar">
    <h3 class="section-title">Finished <span class="count">{finished.length}</span></h3>
    <button class="btn small ghost" onclick={() => api.clearFinishedDownloads()}>Clear</button>
  </div>
  <div class="rows">
    {#each finished as j (j.id)}
      {@const art = cover(j)}
      <div class="row done">
        <span class="thumb" class:app={j.kind !== "game"}>
          {#if art}<img src={art} alt="" />{:else}{j.title.slice(0, 1)}{/if}
        </span>
        <div class="body">
          <div class="head">
            <strong class="title">{j.title}</strong>
            <span class="muted sub">{kindLabel[j.kind]}{j.subtitle ? ` · ${j.subtitle}` : ""}</span>
          </div>
          <span class="detail muted">
            <span class="ok">{j.kind === "game" ? "Downloaded" : "Installed"}</span> · {bytes(j.total)} · {ago(j.finished)}
          </span>
        </div>
      </div>
    {/each}
  </div>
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
  .stat.actions {
    justify-content: center;
    gap: 8px;
  }
  .label {
    font-size: 0.75rem;
    color: var(--muted);
  }
  .stat strong {
    font-size: 1.15rem;
    font-variant-numeric: tabular-nums;
  }
  .stat .muted {
    font-size: 0.8rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  h3 {
    margin: 24px 0 10px;
  }
  .section-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 16px;
    align-items: center;
    background: var(--surface);
    border-radius: 12px;
    padding: 12px 16px;
  }
  .thumb {
    width: 44px;
    height: 44px;
    border-radius: 10px;
    background: var(--surface-2);
    display: grid;
    place-items: center;
    font-weight: 700;
    color: var(--muted);
    overflow: hidden;
    flex: none;
  }
  .thumb.app {
    color: var(--accent);
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 7px;
    min-width: 0;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: 10px;
    min-width: 0;
  }
  .title,
  .sub,
  .detail {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sub,
  .detail {
    font-size: 0.82rem;
  }
  .detail {
    font-variant-numeric: tabular-nums;
    color: var(--text-2);
    min-width: 0;
  }
  .track {
    height: 6px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .track span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transition: width 0.25s linear;
  }
  .paused .track span,
  .failed .track span {
    background: var(--faint);
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-width: 0;
  }
  .steps {
    display: flex;
    gap: 4px;
    list-style: none;
    margin: 0;
    padding: 0;
    flex: none;
  }
  .steps li {
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--faint);
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--surface-2);
  }
  .steps li.done {
    color: var(--muted);
  }
  .steps li.done::before {
    content: "✓ ";
  }
  .steps li.now {
    color: var(--accent-ink);
    background: var(--accent);
  }
  .buttons {
    display: flex;
    gap: 6px;
  }
  .btn.small {
    padding: 8px 14px;
    font-size: 0.85rem;
  }
  .btn.danger {
    background: var(--danger);
    color: var(--accent-ink);
  }
  .ok {
    color: var(--accent);
    font-weight: 600;
  }
  .empty {
    text-align: center;
    padding: 56px 16px;
    max-width: 440px;
    margin: 0 auto;
  }
  .empty svg {
    width: 40px;
    height: 40px;
    fill: none;
    stroke: var(--faint);
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .empty p {
    margin: 8px 0;
  }
  @media (max-width: 600px) {
    .row {
      grid-template-columns: auto minmax(0, 1fr);
    }
    .buttons {
      grid-column: 1 / -1;
      justify-content: flex-end;
    }
    .steps {
      display: none;
    }
  }
</style>
