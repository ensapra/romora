<script lang="ts">
  import ScrollRow from "./ScrollRow.svelte";
  import type { Snippet } from "svelte";
  import { api, type Game } from "./api";
  import GameCard from "./GameCard.svelte";
  import { askDownload, installStage, jobFor, lib, playGame, removeGame, toggleDownload } from "./state.svelte";
  import { artRatio, prefs } from "./prefs.svelte";

  let {
    games,
    query,
    chips = true,
    sections = false,
    between,
    onInfo,
  }: {
    games: Game[];
    query: string;
    chips?: boolean;
    /** Split into "Ready to play" and "Not on this device". */
    sections?: boolean;
    /** Shown between the two sections. */
    between?: Snippet;
    onInfo: (g: Game, cover: string | null) => void;
  } = $props();

  let platform = $state("all");

  /** Plays a game whose way to play is chosen and installed; otherwise opens its options to pick one. */
  async function open(g: Game, cover: string | null) {
    const stopped = lib.installs[g.id]?.problem;
    if (stopped) {
      lib.biosHelp = { gameId: g.id, game: g.name, missing: stopped };
      return;
    }
    const choice = await api.gameChoice(g.id).catch(() => null);
    if (choice && lib.apps.some((a) => a.id === choice)) playGame(g);
    else onInfo(g, cover);
  }
  /** "Port" or "Emu" once the game and the way it plays are both on this device. */
  function tagFor(g: Game): "Port" | "Emu" | null {
    const s = lib.setups[g.id];
    if (!g.downloaded || !s?.installed) return null;
    return s.kind === "emulator" ? "Emu" : "Port";
  }
  const style = $derived(
    `--art-ratio: ${artRatio[prefs.artShape]}; --per-row: ${prefs.perRow}`,
  );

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
</script>

{#if chips && platforms.length > 1}
  <div class="chips"><ScrollRow label="Consoles">
    <button class="chip" class:on={platform === "all"} onclick={() => (platform = "all")}>All</button>
    {#each platforms as [slug, name] (slug)}
      <button class="chip" class:on={platform === slug} onclick={() => (platform = slug)}>{name}</button>
    {/each}
  </ScrollRow></div>
{/if}

{#if shown.length === 0 && query}
  <p class="muted none">Nothing matches “{query}”.</p>
{/if}

{#snippet grid(list: Game[])}
  <div class="grid" {style}>
    {#each list as g (g.id)}
      <GameCard
        game={g}
        stage={installStage(g.id)}
        onDownload={() => askDownload(g)}
        onOpen={(cover) => open(g, cover)}
        paused={jobFor(g.id)?.status === "paused"}
        onToggle={() => toggleDownload(g.id)}
        onDelete={() => removeGame(g)}
        onInfo={(cover) => onInfo(g, cover)}
        tag={tagFor(g)}
      />
    {/each}
  </div>
{/snippet}

{#if sections}
  {@const ready = shown.filter((g) => g.downloaded)}
  {@const rest = shown.filter((g) => !g.downloaded)}
  {#if ready.length}
    <h3 class="section">Ready to play <span>{ready.length}</span></h3>
    {@render grid(ready)}
  {/if}
  {@render between?.()}
  {#if rest.length}
    <h3 class="section">Not on this device <span>{rest.length}</span></h3>
    {@render grid(rest)}
  {/if}
{:else}
  {@render grid(shown)}
{/if}

<style>
  .chips {
    min-width: 0;
    margin-bottom: 18px;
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
    grid-template-columns: repeat(var(--per-row, 6), minmax(0, 1fr));
    gap: 22px 18px;
  }
  @media (max-width: 600px) {
    .grid {
      gap: 16px 12px;
    }
  }
  .section {
    margin: 8px 0 14px;
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    font-weight: 600;
  }
  .section span {
    margin-left: 6px;
    color: var(--faint);
  }
  .grid + .section,
  :global(.between) + .section {
    margin-top: 34px;
  }
  .none {
    padding: 40px 0;
    text-align: center;
  }
</style>
