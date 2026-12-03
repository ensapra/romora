<script lang="ts">
  import { onMount } from "svelte";
  import { api, onFinished, onProgress, type Game, type SetupState } from "./api";
  import GameCard from "./GameCard.svelte";
  import logo from "./assets/logo.svg";
  import GameInfo from "./GameInfo.svelte";
  import HintBar from "./HintBar.svelte";
  import { focusFirst, onAction, pad } from "./gamepad.svelte";

  let { setup, onOpenSettings }: { setup: SetupState; onOpenSettings: () => void } = $props();

  let games = $state<Game[]>([]);
  let loading = $state(true);
  let error = $state("");
  let query = $state("");
  let platform = $state("all");
  /** Download progress 0..1 by game id, only while downloading. */
  let progress = $state<Record<string, number>>({});
  let notice = $state("");
  let info = $state<{ id: string; cover: string | null } | null>(null);
  const infoGame = $derived(info ? games.find((g) => g.id === info!.id) : undefined);

  const platforms = $derived(
    [...new Map(games.map((g) => [g.platform, g.platform_name])).entries()].sort((a, b) => a[1].localeCompare(b[1])),
  );
  const shown = $derived(
    games.filter(
      (g) =>
        (platform === "all" || g.platform === platform) &&
        g.name.toLowerCase().includes(query.trim().toLowerCase()),
    ),
  );
  const onDevice = $derived(games.filter((g) => g.downloaded).length);

  async function load(refresh = false) {
    loading = true;
    error = "";
    try {
      games = await api.listGames(refresh);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  function patch(id: string, change: Partial<Game>) {
    games = games.map((g) => (g.id === id ? { ...g, ...change } : g));
  }

  async function download(g: Game) {
    progress[g.id] = 0;
    try {
      await api.download(g.id);
    } catch (e) {
      delete progress[g.id];
      notice = `Could not download ${g.name}: ${e}`;
    }
  }

  async function remove(g: Game) {
    try {
      await api.deleteLocal(g.id);
      patch(g.id, { downloaded: false });
    } catch (e) {
      notice = `Could not remove ${g.name}: ${e}`;
    }
  }

  function cyclePlatform(step: number) {
    const order = ["all", ...platforms.map(([slug]) => slug)];
    const i = order.indexOf(platform);
    platform = order[(i + step + order.length) % order.length];
  }

  onMount(() => {
    load().then(() => pad.active && focusFirst("[data-card]"));
    const offAction = onAction((a) => {
      if (a === "menu") {
        onOpenSettings();
        return true;
      }
      if (a === "prev" || a === "next") {
        cyclePlatform(a === "prev" ? -1 : 1);
        queueMicrotask(() => focusFirst("[data-card]"));
        return true;
      }
      if (a === "back" && document.activeElement instanceof HTMLInputElement) {
        document.activeElement.blur();
        focusFirst("[data-card]");
        return true;
      }
    });
    const offProgress = onProgress((p) => {
      progress[p.id] = p.total > 0 ? p.received / p.total : 0;
    });
    const offFinished = onFinished((f) => {
      delete progress[f.id];
      if (f.error) {
        notice = `Download failed: ${f.error}`;
      } else if (!f.cancelled) {
        patch(f.id, { downloaded: true });
      }
    });
    return () => {
      offAction();
      offProgress();
      offFinished();
    };
  });
</script>

<div class="library">
  <header>
    <img class="mark" src={logo} alt="Romora" />
    <input class="field search" type="search" placeholder="Search your games" bind:value={query} />
    <button class="btn ghost square" onclick={() => load(true)} title="Refresh library" aria-label="Refresh library" disabled={loading}>
      <svg viewBox="0 0 24 24" class:spin={loading}><path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5" /></svg>
    </button>
    <button class="btn ghost square" onclick={onOpenSettings} title="Settings" aria-label="Settings">
      <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" /></svg>
    </button>
  </header>

  {#if platforms.length > 1}
    <nav class="chips">
      <button class="chip" class:on={platform === "all"} onclick={() => (platform = "all")}>All</button>
      {#each platforms as [slug, name] (slug)}
        <button class="chip" class:on={platform === slug} onclick={() => (platform = slug)}>{name}</button>
      {/each}
    </nav>
  {/if}

  {#if notice}
    <div class="notice">
      <span>{notice}</span>
      <button class="btn ghost" onclick={() => (notice = "")}>Dismiss</button>
    </div>
  {/if}

  {#if error}
    <div class="empty">
      <p class="error">{error}</p>
      <button class="btn" onclick={() => load(true)}>Try again</button>
    </div>
  {:else if loading && games.length === 0}
    <div class="grid">
      {#each Array(12) as _}
        <div class="skeleton"></div>
      {/each}
    </div>
  {:else if games.length === 0}
    <div class="empty">
      <p class="muted">No games found{setup.source === "romm" ? " on your RomM server" : " in your folder"}.</p>
    </div>
  {:else}
    <div class="grid">
      {#each shown as g (g.id)}
        <GameCard
          game={g}
          progress={progress[g.id]}
          onDownload={() => download(g)}
          onCancel={() => api.cancelDownload(g.id)}
          onDelete={() => remove(g)}
          onInfo={(cover) => (info = { id: g.id, cover })}
        />
      {/each}
    </div>
    <footer class="muted" class:padded={pad.active}>
      {games.length} games{setup.source === "romm" ? ` · ${onDevice} on this device` : ""}
    </footer>
  {/if}
</div>

{#if info && infoGame}
  <GameInfo
    game={infoGame}
    cover={info.cover}
    downloading={progress[infoGame.id] !== undefined}
    onClose={() => (info = null)}
    onDownload={() => (download(infoGame), (info = null))}
    onDelete={() => (remove(infoGame), (info = null))}
  />
{:else}
  <HintBar
    hints={[
      { action: "confirm", label: "Select" },
      { action: "options", label: "Info" },
      { action: "prev", label: "Console" },
      { action: "menu", label: "Settings" },
    ]}
  />
{/if}

<style>
  .padded {
    margin-bottom: 48px;
  }
  .library {
    max-width: 1320px;
    margin: 0 auto;
    padding: 24px 28px 40px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 18px;
  }
  .mark {
    height: 30px;
    margin-right: 8px;
  }
  .search {
    flex: 1;
    max-width: 520px;
    margin-right: auto;
  }
  .square {
    padding: 10px;
  }
  .square svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    display: block;
  }
  .spin {
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .chips {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding-bottom: 6px;
    margin-bottom: 18px;
    scrollbar-width: none;
  }
  .chip {
    border: 0;
    border-radius: 999px;
    padding: 7px 14px;
    background: var(--surface);
    color: var(--muted);
    white-space: nowrap;
    font-size: 0.88rem;
    font-weight: 500;
  }
  .chip.on {
    background: var(--text);
    color: var(--bg);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 22px 18px;
  }
  .skeleton {
    aspect-ratio: 3 / 4;
    border-radius: var(--radius);
    background: linear-gradient(100deg, var(--surface) 40%, var(--surface-2) 50%, var(--surface) 60%);
    background-size: 200% 100%;
    animation: shimmer 1.4s infinite;
  }
  @keyframes shimmer {
    to {
      background-position: -200% 0;
    }
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    padding: 80px 0;
  }
  .notice {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    background: var(--surface);
    border-left: 3px solid var(--danger);
    border-radius: 10px;
    padding: 8px 8px 8px 14px;
    margin-bottom: 18px;
    font-size: 0.9rem;
  }
  @media (max-width: 600px) {
    .library {
      padding: 14px 14px 32px;
    }
    header {
      gap: 4px;
    }
    .mark {
      height: 26px;
      margin-right: 4px;
    }
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
      gap: 16px 12px;
    }
  }
  footer {
    margin-top: 32px;
    font-size: 0.85rem;
    text-align: center;
  }
</style>
