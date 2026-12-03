<script lang="ts">
  import { onMount } from "svelte";
  import { api, imageSrc, type Game, type JobStatus } from "./api";
  import { prefs } from "./prefs.svelte";

  let {
    game,
    progress,
    status,
    onDownload,
    onToggle,
    onDelete,
    onInfo,
  }: {
    game: Game;
    /** 0..1 while downloading, undefined otherwise. */
    progress: number | undefined;
    /** Where its download stands in the queue, if it has one. */
    status?: JobStatus;
    onDownload: () => void;
    /** Pauses the download, or resumes a paused one. Cancelling lives in the Downloads tab. */
    onToggle: () => void;
    onDelete: () => void;
    onInfo: (cover: string | null) => void;
  } = $props();

  let el: HTMLElement;
  let cover = $state<string | null>(null);
  let confirmDelete = $state(false);

  const downloading = $derived(progress !== undefined);
  const paused = $derived(status === "paused");
  const waitLabel = $derived(paused ? "Paused" : status === "queued" ? "Queued" : "");
  const R = 26;
  const C = 2 * Math.PI * R;

  // Load covers only when the card scrolls into view.
  // The controller's options button (Triangle, Y, X) opens the info panel.
  onMount(() => {
    const info = () => onInfo(cover);
    el.addEventListener("romora-options", info);
    return () => el.removeEventListener("romora-options", info);
  });

  onMount(() => {
    cover = imageSrc(game.cover);
    if (cover || !game.has_cover) return;
    const io = new IntersectionObserver(async ([entry]) => {
      if (!entry.isIntersecting) return;
      io.disconnect();
      cover = imageSrc(await api.gameCover(game.id).catch(() => null));
    }, { rootMargin: "300px" });
    io.observe(el);
    return () => io.disconnect();
  });

  function primary() {
    if (downloading) onToggle();
    else if (!game.downloaded) onDownload();
    else onInfo(cover);
  }

  function sizeLabel(bytes: number) {
    if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
    return `${Math.max(1, Math.round(bytes / 1024 ** 2))} MB`;
  }
</script>

<div class="card" class:missing={!game.downloaded} bind:this={el}>
  <button
    class="art"
    data-card
    onclick={primary}
    oncontextmenu={(e) => (e.preventDefault(), onInfo(cover))}
    title={downloading ? (paused ? "Resume download" : "Pause download") : game.downloaded ? game.name : `Download ${game.name}`}
  >
    {#if cover}
      <img src={cover} alt="" loading="lazy" />
    {:else}
      <span class="placeholder">{game.name.slice(0, 1)}</span>
    {/if}

    {#if downloading}
      <span class="overlay" class:paused>
        <svg class="ring" viewBox="0 0 64 64">
          <circle cx="32" cy="32" r={R} class="track" />
          <circle cx="32" cy="32" r={R} class="bar" stroke-dasharray={C} stroke-dashoffset={C * (1 - (progress ?? 0))} />
        </svg>
        <span class="pct">{Math.floor((progress ?? 0) * 100)}%</span>
        {#if waitLabel}<span class="state">{waitLabel}</span>{/if}
        <span class="cancel">{paused ? "Resume" : "Pause"}</span>
      </span>
    {:else if !game.downloaded}
      <span class="overlay hover">
        <span class="dl">
          <svg viewBox="0 0 24 24"><path d="M12 4v11m0 0l-4.5-4.5M12 15l4.5-4.5M5 19h14" /></svg>
        </span>
        <span class="size">{sizeLabel(game.size)}</span>
      </span>
    {/if}
  </button>

  <div class="meta">
    <div class="text">
      {#if prefs.showName}<span class="name" title={game.name}>{game.name}</span>{/if}
      {#if prefs.showPlatform}<span class="platform">{game.platform_name}</span>{/if}
    </div>
    <button class="mini icon" onclick={() => onInfo(cover)} title="Game info" aria-label="Game info">
      <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 8h.01" /></svg>
    </button>
    {#if game.downloaded && game.deletable}
      {#if confirmDelete}
        <button class="mini danger" onclick={() => ((confirmDelete = false), onDelete())}>Remove</button>
        <button class="mini" onclick={() => (confirmDelete = false)} aria-label="Keep">✕</button>
      {:else}
        <button class="mini icon" onclick={() => (confirmDelete = true)} title="Remove from this device" aria-label="Remove from this device">
          <svg viewBox="0 0 24 24"><path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12" /></svg>
        </button>
      {/if}
    {/if}
  </div>
</div>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .art {
    position: relative;
    aspect-ratio: var(--art-ratio, 3 / 4);
    width: 100%;
    padding: 0;
    border: 2px solid transparent;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--surface);
    transition: border-color 0.15s, transform 0.15s;
  }
  .art:hover,
  .art:focus-visible {
    border-color: var(--accent);
    outline: none;
    transform: translateY(-2px);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: filter 0.25s, opacity 0.25s;
  }
  .missing img,
  .missing .placeholder {
    filter: grayscale(1);
    opacity: 0.4;
  }
  .placeholder {
    display: grid;
    place-items: center;
    height: 100%;
    font-size: 2.6rem;
    font-weight: 700;
    color: var(--muted);
  }
  .overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    background: rgba(14, 16, 21, 0.45);
  }
  .overlay.hover {
    opacity: 0;
    transition: opacity 0.15s;
  }
  .art:hover .overlay.hover,
  .art:focus-visible .overlay.hover {
    opacity: 1;
  }
  .ring {
    width: 64px;
    height: 64px;
    transform: rotate(-90deg);
  }
  .ring circle {
    fill: none;
    stroke-width: 5;
  }
  .track {
    stroke: rgba(236, 238, 242, 0.18);
  }
  .bar {
    stroke: var(--accent);
    stroke-linecap: round;
    transition: stroke-dashoffset 0.2s linear;
  }
  .pct {
    position: absolute;
    font-weight: 700;
    font-size: 0.85rem;
    top: calc(50% - 0.6em);
  }
  .paused .bar {
    stroke: var(--muted);
  }
  .state {
    position: absolute;
    top: calc(50% + 40px);
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--muted);
  }
  .art:hover .state {
    opacity: 0;
  }
  .cancel {
    position: absolute;
    bottom: 14px;
    font-size: 0.8rem;
    color: var(--muted);
    opacity: 0;
    transition: opacity 0.15s;
  }
  .art:hover .cancel {
    opacity: 1;
  }
  .dl {
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: var(--accent);
    display: grid;
    place-items: center;
  }
  .dl svg {
    width: 24px;
    height: 24px;
    fill: none;
    stroke: var(--accent-ink);
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .size {
    font-size: 0.8rem;
    font-weight: 600;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .missing .name {
    color: var(--muted);
  }
  .platform {
    font-size: 0.8rem;
    color: var(--muted);
  }
  .mini {
    border: 0;
    background: var(--surface-2);
    border-radius: 8px;
    padding: 6px 10px;
    font-size: 0.8rem;
    font-weight: 600;
  }
  .mini.icon {
    background: transparent;
    padding: 6px;
    opacity: 0;
    transition: opacity 0.15s;
  }
  .card:hover .mini.icon,
  .mini.icon:focus-visible {
    opacity: 1;
  }
  .mini.icon svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: var(--muted);
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    display: block;
  }
  .mini.danger {
    background: var(--danger);
    color: var(--accent-ink);
  }
</style>
