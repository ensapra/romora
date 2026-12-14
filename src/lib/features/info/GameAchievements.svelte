<script lang="ts">
  import { onMount } from "svelte";
  import { api, openUrl, type GameAchievements, picture } from "$lib/api/api";
  import { prefs } from "$lib/state/prefs.svelte";

  let { gameId, compact = false }: { gameId: string; compact?: boolean } = $props();

  let ra = $state<GameAchievements | null>(null);
  let error = $state("");
  let all = $state(false);

  onMount(() => {
    api.raGameProgress(gameId).then((s) => (ra = s)).catch((e) => (error = String(e)));
  });

  const progress = $derived(ra?.status === "found" ? ra.progress : null);
  const recent = $derived(progress?.achievements.filter((a) => a.unlocked).slice(0, 3) ?? []);
  const awards: Record<string, string> = {
    mastered: "Mastered",
    completed: "Completed",
    "beaten-hardcore": "Beaten",
    "beaten-softcore": "Beaten",
  };

  function day(iso: string | null) {
    if (!iso) return "";
    return new Date(iso).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
  }
</script>

<!-- Only games that have achievements get this section. Signed out, a short note says so
     (the player can turn it off in Settings > Achievements). -->
{#if ra?.status === "signed_out" && prefs.raSignedOutNote}
  <section class="ra" class:compact aria-label="Achievements">
    <h3 class="section-title">Achievements</h3>
    <p class="card muted small signed-out">Not signed in to RetroAchievements. Sign in under Settings › Achievements.</p>
  </section>
{:else if progress && progress.total > 0}
  <section class="ra" class:compact aria-label="Achievements">
    <h3 class="section-title">
      Achievements
      {#if progress?.award}<span class="award">{awards[progress.award] ?? progress.award}</span>{/if}
    </h3>
    <div class="card">
      {#if error}
        <p class="muted small">Could not load achievements: {error}</p>
      {:else if !progress}
        <p class="muted small">No RetroAchievements set matches this game.</p>
      {:else}
        {#if progress.total === 0}
          <p class="muted small">This game has no achievements yet.</p>
        {:else}
          <div class="summary">
            <strong>{progress.earned} / {progress.total}</strong>
            <span class="muted">{progress.points_earned} / {progress.points} points</span>
          </div>
          <div class="bar" role="progressbar" aria-valuemin="0" aria-valuemax={progress.total} aria-valuenow={progress.earned}>
            <span style="width: {(progress.earned / progress.total) * 100}%"></span>
          </div>

          {#if !all && recent.length}
            <ul class="list">
              {#each recent as a (a.id)}
                <li>
                  <img src={picture(a.badge)} alt="" loading="lazy" />
                  <div><strong>{a.title}</strong><span class="muted">{day(a.unlocked)}{a.hardcore ? " · Hardcore" : ""}</span></div>
                </li>
              {/each}
            </ul>
          {:else if all}
            <ul class="list">
              {#each progress.achievements as a (a.id)}
                <li class:locked={!a.unlocked}>
                  <img src={picture(a.badge)} alt="" loading="lazy" />
                  <div>
                    <strong>{a.title}</strong>
                    <span class="muted">{a.description}</span>
                  </div>
                  <span class="points muted">{a.points}</span>
                </li>
              {/each}
            </ul>
          {/if}
        {/if}
        <div class="links">
          {#if progress.total > 0}
            <button class="more" onclick={() => (all = !all)}>{all ? "Show recent" : `Show all ${progress.total}`}</button>
          {/if}
          <button class="more" onclick={() => openUrl(progress.url)}>Open on RetroAchievements</button>
          {#if ra?.status === "found" && ra.matched_by === "title"}<span class="muted small">Matched by title</span>{/if}
        </div>
      {/if}
    </div>
  </section>
{/if}

<style>
  .compact h3 { font-size: var(--font-body-sm); }
  .signed-out { margin: 0; }
  .compact .card { padding: 10px; gap: 8px; }
  .compact .summary { font-size: var(--font-caption); flex-wrap: wrap; gap: 4px; }
  .compact li { grid-template-columns: 28px minmax(0, 1fr) auto; gap: 8px; }
  .compact li img { width: 28px; height: 28px; border-radius: var(--radius-xs); }
  .compact .list { max-height: 180px; }
  .compact .links { gap: 8px; }
  .compact .more { font-size: var(--font-caption); }

  h3 {
    margin: 0 0 8px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    background: var(--surface-2);
    border-radius: var(--radius-card);
    padding: 14px;
  }
  .award {
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: var(--font-xs);
    font-weight: 600;
    letter-spacing: 0;
    text-transform: none;
  }
  .summary {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    font-size: var(--font-body-sm);
  }
  .bar {
    height: 6px;
    border-radius: 999px;
    background: var(--line);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    border-radius: inherit;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 320px;
    overflow-y: auto;
  }
  li {
    display: grid;
    grid-template-columns: 40px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
  }
  li img {
    width: 40px;
    height: 40px;
    border-radius: var(--radius-sm);
    background: var(--surface);
  }
  li div {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  li strong {
    font-size: var(--font-small);
    font-weight: 600;
  }
  li .muted {
    font-size: var(--font-caption);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .locked {
    opacity: 0.55;
  }
  .points {
    font-size: var(--font-caption);
    font-variant-numeric: tabular-nums;
  }
  .links {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 14px;
  }
  .more {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    font-weight: 600;
    font-size: var(--font-small);
  }
  .small {
    font-size: var(--font-caption);
    margin: 0;
  }
</style>
