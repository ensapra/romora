<script lang="ts">
  import { api, type DownloadJob, type Step } from "../api";
  import AppThumb from "../AppThumb.svelte";
  import { catalogItem } from "../catalog.svelte";
  import { speedHistory } from "../downloadGraph.svelte";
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
  const kindLabel = { game: "Game", emulator: "Emulator", recomp: "Port" } as const;

  const q = $derived(query.trim().toLowerCase());
  const matches = (j: DownloadJob) => !q || j.title.toLowerCase().includes(q) || j.subtitle.toLowerCase().includes(q);
  const active = $derived(lib.jobs.filter((j) => j.status !== "done" && matches(j)));
  /** Steam style: what downloads now sits on top, the rest waits in the queue below. */
  const current = $derived(active.find((j) => j.status === "running") ?? null);
  const queue = $derived(active.filter((j) => j !== current));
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

  /** The catalog entry of a port or emulator job ("app:<id>"), for its picture. */
  const itemOf = (j: DownloadJob) => (j.kind === "game" ? undefined : catalogItem(j.id.replace(/^app:/, "")));

  // The speed graph: an area over the last few minutes, scaled to its peak.
  const W = 600;
  const H = 92;
  const peak = $derived(Math.max(1, ...speedHistory.samples));
  const graph = $derived.by(() => {
    const s = speedHistory.samples;
    if (s.length < 2) return "";
    const x = (i: number) => (i / (s.length - 1)) * W;
    const y = (v: number) => H - (v / peak) * (H - 8);
    return `M0 ${H} ` + s.map((v, i) => `L${x(i).toFixed(1)} ${y(v).toFixed(1)}`).join(" ") + ` L${W} ${H} Z`;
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

{#snippet thumb(j: DownloadJob)}
  <span class="thumb"><AppThumb item={itemOf(j)} cover={cover(j)} name={j.title} /></span>
{/snippet}

{#snippet buttons(j: DownloadJob)}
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
{/snippet}

{#snippet row(j: DownloadJob)}
  <div class="row" class:failed={j.status === "failed"} class:paused={j.status === "paused"} class:waiting={j.status !== "running" && j.status !== "done"} class:done={j.status === "done"}>
    {@render thumb(j)}
    <div class="body">
      <div class="head">
        <strong class="title">{j.title}</strong>
        <span class="muted sub">{kindLabel[j.kind]}{j.subtitle ? ` · ${j.subtitle}` : ""}</span>
      </div>
      <div class="track" role="progressbar" aria-label="{j.title} progress" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round((j.status === "done" ? 1 : pct(j)) * 100)}>
        <span style="width: {(j.status === 'done' ? 1 : pct(j)) * 100}%"></span>
      </div>
      <div class="foot">
        {#if j.status === "done"}
          <span class="detail muted"><span class="ok">{j.kind === "game" ? "Downloaded" : "Installed"}</span> · {bytes(j.total)} · {ago(j.finished)}</span>
        {:else}
          <span class="detail" class:error={j.status === "failed"}>{detail(j)}</span>
          {#if j.steps.length > 1}
            <ol class="steps" aria-label="Steps">
              {#each j.steps as s (s)}<li class={stepState(j, s)}>{stepLabel[s]}</li>{/each}
            </ol>
          {/if}
        {/if}
      </div>
    </div>
    {#if j.status !== "done"}{@render buttons(j)}{/if}
  </div>
{/snippet}

<section class="now" aria-label="Downloading">
  <!-- One compact strip, like a game launcher: the speed graph, then the figures beside it. -->
  <div class="strip">
    <svg class="graph" role="img" aria-label="Download speed over the last few minutes" viewBox="0 0 {W} {H}" preserveAspectRatio="none">
      <defs>
        <linearGradient id="speed-fill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="var(--accent)" stop-opacity="0.45" />
          <stop offset="1" stop-color="var(--accent)" stop-opacity="0.02" />
        </linearGradient>
      </defs>
      {#if graph}<path d={graph} fill="url(#speed-fill)" stroke="var(--accent)" stroke-width="1.5" vector-effect="non-scaling-stroke" />{/if}
    </svg>
    <div class="figures">
      <strong class="state">{running.length ? "Downloading" : waiting.length ? "Paused" : "Idle"}</strong>
      <div class="grid">
        <div><strong>{running.length ? `${bytes(speed)}/s` : "—"}</strong><span class="label">Speed</span></div>
        <div><strong>{speedHistory.samples.length ? `${bytes(peak)}/s` : "—"}</strong><span class="label">Peak</span></div>
        <div><strong>{running.length ? duration(overallEta) : "—"}</strong><span class="label">Time left</span></div>
        <div><strong>{remaining > 0 ? bytes(remaining) : "—"}</strong><span class="label">To download</span></div>
      </div>
    </div>
  </div>
  {#if current}
    <div class="current">
      {@render row(current)}
      <span class="muted when">{finishAt(overallEta)}</span>
    </div>
  {:else}
    <p class="muted idle">{waiting.length ? `Nothing downloading · ${waiting.length} waiting or paused` : "Nothing downloading"}</p>
  {/if}
</section>

{#if active.length === 0 && finished.length === 0}
  <div class="empty">
    <svg viewBox="0 0 24 24"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
    <p><strong>{q ? `Nothing matches “${query}”` : "No downloads"}</strong></p>
    <p class="muted">Games from your Library and ports or emulators from the Store show up here. Closing Romora mid download is fine: it carries on next time.</p>
  </div>
{/if}

{#if queue.length}
  <div class="section-bar">
    <h3 class="section-title">Queue <span class="count">{queue.length}</span></h3>
    <span class="bar-buttons">
      <button class="btn small ghost" disabled={!canPause} onclick={() => api.pauseAllDownloads()}>Pause all</button>
      <button class="btn small ghost" disabled={!canResume} onclick={() => api.resumeAllDownloads()}>Resume all</button>
    </span>
  </div>
  <div class="rows">
    {#each queue as j (j.id)}{@render row(j)}{/each}
  </div>
{/if}

{#if finished.length}
  <div class="section-bar">
    <h3 class="section-title">Completed <span class="count">{finished.length}</span></h3>
    <button class="btn small ghost" onclick={() => api.clearFinishedDownloads()}>Clear</button>
  </div>
  <div class="rows">
    {#each finished as j (j.id)}{@render row(j)}{/each}
  </div>
{/if}

<style>
  /* Top: the speed graph with its figures, then what is downloading now. */
  .now {
    background: var(--surface);
    border-radius: var(--radius);
    overflow: hidden;
    margin-bottom: 8px;
  }
  .strip {
    display: flex;
    align-items: stretch;
    min-height: 92px;
    background: linear-gradient(to bottom, transparent, color-mix(in srgb, var(--accent) 5%, transparent));
  }
  .graph {
    flex: 1;
    min-width: 0;
    height: 92px;
    display: block;
    border-right: 1px solid var(--line);
  }
  .figures {
    flex: none;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 6px;
    padding: 10px 18px;
  }
  .state {
    font-size: 0.72rem;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .figures .grid {
    display: grid;
    grid-template-columns: repeat(4, auto);
    gap: 4px 22px;
  }
  .figures .grid div {
    display: flex;
    flex-direction: column;
  }
  .label {
    font-size: 0.7rem;
    color: var(--muted);
  }
  .figures .grid strong {
    font-size: 0.95rem;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  @media (max-width: 700px) {
    .strip { flex-direction: column; }
    .graph { height: 64px; border-right: 0; border-bottom: 1px solid var(--line); }
    .figures { padding: 10px 14px; }
    .figures .grid { grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 4px 10px; }
  }
  .current {
    border-top: 1px solid var(--line);
  }
  .current .row {
    background: transparent;
    border-radius: 0;
  }
  .when {
    display: block;
    padding: 0 16px 12px;
    font-size: 0.8rem;
  }
  .idle {
    margin: 0;
    padding: 14px 18px;
    border-top: 1px solid var(--line);
    font-size: 0.9rem;
  }
  .bar-buttons {
    display: flex;
    gap: 4px;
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
    min-width: 0;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 16px;
    align-items: center;
    background: var(--surface);
    border-radius: 12px;
    padding: 12px 16px;
  }
  .thumb {
    display: contents;
  }
  /* Waiting in the queue: black and white until its turn. */
  .waiting :global(.app-thumb) {
    filter: grayscale(1);
    opacity: 0.75;
  }
  .waiting .track span {
    background: var(--faint);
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
      --thumb-w: 80px;
    }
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
