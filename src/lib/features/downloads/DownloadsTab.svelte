<script lang="ts">
  // Downloads: what is coming in now on top, then the queue, then what is done.
  import { api, type DownloadJob } from "$lib/api/api";
  import AppRow from "$lib/components/AppRow.svelte";
  import { appUpdates, updateApp, updating } from "$lib/state/appUpdates.svelte";
  import { catalogItem } from "$lib/state/catalog.svelte";
  import { wantCovers } from "$lib/state/gameCovers.svelte";
  import { lib } from "$lib/state/state.svelte";
  import EmptyState from "$lib/ui/EmptyState.svelte";
  import Section from "$lib/ui/Section.svelte";
  import DownloadRow from "./DownloadRow.svelte";
  import SpeedStrip from "./SpeedStrip.svelte";
  import { gameIdOf } from "./jobs";

  let { query }: { query: string } = $props();

  const q = $derived(query.trim().toLowerCase());
  const matches = (j: DownloadJob) => !q || j.title.toLowerCase().includes(q) || j.subtitle.toLowerCase().includes(q);
  const active = $derived(lib.jobs.filter((j) => j.status !== "done" && matches(j)));
  /** Steam style: what downloads now sits on top, the rest waits in the queue below. */
  const current = $derived(active.find((j) => j.status === "running") ?? null);
  const queue = $derived(active.filter((j) => j !== current));
  const finished = $derived(lib.jobs.filter((j) => j.status === "done" && matches(j)).sort((a, b) => (b.finished ?? 0) - (a.finished ?? 0)));

  /** Installed ports and emulators with a newer release that isn't on its way yet. */
  const outdated = $derived(
    appUpdates()
      .filter((u) => !updating(u.id))
      .map((u) => ({ ...u, item: catalogItem(u.id), name: catalogItem(u.id)?.name ?? u.id }))
      .filter((u) => !q || u.name.toLowerCase().includes(q)),
  );

  const running = $derived(lib.jobs.filter((j) => j.status === "running"));
  const queued = $derived(lib.jobs.filter((j) => j.status === "queued"));
  const paused = $derived(lib.jobs.filter((j) => j.status === "paused"));
  const speed = $derived(running.reduce((n, j) => n + j.speed, 0));
  const left = $derived([...running, ...queued].reduce((n, j) => n + Math.max(0, j.total - j.received), 0));
  const eta = $derived(speed > 0 ? left / speed : null);
  const canResume = $derived(paused.length > 0 || lib.jobs.some((j) => j.status === "failed"));

  const finishAt = (secs: number) => new Date(Date.now() + secs * 1000).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

  $effect(() => {
    wantCovers(lib.jobs.flatMap((j) => (j.kind === "game" || j.kind === "save" ? lib.games.filter((g) => g.id === gameIdOf(j)) : [])));
  });
</script>

{#snippet rows(jobs: DownloadJob[])}
  <div class="rows">{#each jobs as j (j.id)}<DownloadRow job={j} />{/each}</div>
{/snippet}

<!-- Only while something comes in: with nothing to show, what is done comes first. -->
{#if current}
  <section class="now" aria-label="Downloading">
    <SpeedStrip state="Downloading" active {speed} {left} {eta} />
    <DownloadRow job={current} flat />
    {#if eta !== null}<p class="muted when">Done around {finishAt(eta)}</p>{/if}
  </section>
{/if}

{#if outdated.length}
  <Section title="Updates" count={outdated.length}>
    {#snippet actions()}
      {#if outdated.length > 1}<button class="btn ghost compact-btn" onclick={() => outdated.forEach(updateApp)}>Update all</button>{/if}
    {/snippet}
    <ul class="choices" aria-label="Updates">
      {#each outdated as u (u.id)}
        <li>
          <AppRow item={u.item} title={u.name}>
            {#snippet detail()}{u.current ? `${u.current} → ` : ""}{u.latest}{/snippet}
            <button class="btn compact-btn" aria-label="Update {u.name}" onclick={() => updateApp(u)}>Update</button>
          </AppRow>
        </li>
      {/each}
    </ul>
  </Section>
{/if}

{#if active.length === 0 && finished.length === 0}
  <EmptyState
    icon="download"
    title={q ? `Nothing matches “${query}”` : "No downloads"}
    text="Games from your Library, ports or emulators from the Store, and saves going to or coming from RomM show up here. Closing Romora mid download is fine: it carries on next time."
  />
{/if}

{#if queue.length}
  <Section title="Queue" count={queue.length}>
    {#snippet actions()}
      <span class="buttons">
        <button class="btn ghost compact-btn" disabled={!running.length && !queued.length} onclick={() => api.pauseAllDownloads()}>Pause all</button>
        <button class="btn ghost compact-btn" disabled={!canResume} onclick={() => api.resumeAllDownloads()}>Resume all</button>
      </span>
    {/snippet}
    {@render rows(queue)}
  </Section>
{/if}

{#if finished.length}
  <Section title="Completed" count={finished.length}>
    {#snippet actions()}<button class="btn ghost compact-btn" onclick={() => api.clearFinishedDownloads()}>Clear</button>{/snippet}
    <ul class="done">{#each finished as j (j.id)}<li><DownloadRow job={j} /></li>{/each}</ul>
  </Section>
{/if}

<style>
  .now { margin-bottom: 24px; border-radius: var(--radius); background: var(--surface); overflow: hidden; }
  .now > :global(* + *) { border-top: 1px solid var(--line); }
  .now > .when { margin: 0; padding: 0 16px 12px; border: 0; font-size: var(--font-caption); }
  .rows { display: flex; flex-direction: column; gap: 6px; }
  /* What is done: one quiet list, a line each. */
  .done { list-style: none; margin: 0; padding: 0; border-radius: var(--radius); background: var(--surface); overflow: hidden; }
  .done > li + li { border-top: 1px solid var(--line); }
  .buttons { display: flex; gap: 4px; }
</style>
