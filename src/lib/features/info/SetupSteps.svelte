<script lang="ts">
  // What a game needs to be played, as three small chips: the game, its way to play, its save. Grey:
  // not there yet. Its own colour: done, or filling in step with the cover. "!": needs you, and
  // pressing it does what is needed.
  import type { Game } from "$lib/api/api";
  import { fillOf, watchFill } from "$lib/state/fill.svelte";
  import { settleSaves } from "$lib/state/gameSaves.svelte";
  import { installStage } from "$lib/state/installs.svelte";
  import { lib } from "$lib/state/state.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import type { IconName } from "$lib/ui/icons";

  let { game, wayName, missingWay }: {
    game: Game;
    /** The port or emulator it plays with. */
    wayName?: string;
    /** The game is here, but nothing to play it with is installed. */
    missingWay: boolean;
  } = $props();

  const stage = $derived(installStage(game.id));
  const installing = $derived(!!stage || lib.progress[game.id] !== undefined);
  $effect(() => (stage ? watchFill(game.id) : undefined));
  const fill = $derived(fillOf(game.id));
  const saveIssue = $derived(installing ? undefined : lib.saveIssues[game.id]);

  /** Shows which BIOS files are missing. */
  function whatIsMissing() {
    const missing = lib.installs[game.id]?.problem;
    if (missing) lib.biosHelp = { gameId: game.id, game: game.name, missing };
  }

  interface Step { icon: IconName; colour: string; label: string; done: boolean; level: number; fix?: { label: string; title: string; run: () => void } }
  const steps = $derived<Step[]>([
    { icon: "game", colour: "var(--step-rom)", label: "Game", done: game.downloaded, level: fill.r },
    {
      icon: "emulator", colour: "var(--step-app)", label: wayName ?? "Emulator or port", done: !missingWay, level: fill.g,
      fix: stage?.problem ? { label: "What's missing?", title: `${wayName ?? "Emulator or port"}: click to see what's missing`, run: whatIsMissing } : undefined,
    },
    {
      icon: "save", colour: "var(--step-setup)", label: installing || saveIssue ? "Save" : "Save synced", done: !saveIssue, level: fill.b,
      fix: saveIssue ? { label: "Sync save", title: `${saveIssue}: click to sync`, run: () => settleSaves(game.id, game.name, null, "after_play") } : undefined,
    },
  ]);
</script>

<div class="steps" role="group" aria-label="Ready to play">
  {#each steps as { icon, colour, label, done, level, fix } (icon)}
    {@const full = installing ? level >= 0.999 : done}
    <svelte:element
      this={fix ? "button" : "span"}
      role={fix ? undefined : "img"}
      aria-label={fix?.label ?? label}
      title={fix?.title ?? label}
      onclick={fix?.run}
      class="chip"
      class:todo={!full && !(installing && level > 0.001)}
      style:--level="{Math.round((installing ? level : done ? 1 : 0) * 100)}%"
      style:--c={colour}
    >
      <span class="kind"><Icon name={icon} size="15px" /></span>
      {#if fix}<span class="fix"><Icon name="attention" size="13px" weight={2.6} /></span>{:else if full}<Icon name="check" size="13px" weight={2.6} />{/if}
    </svelte:element>
  {/each}
</div>

<style>
  .steps { display: flex; gap: 6px; }
  .chip {
    display: inline-flex; align-items: center; gap: 4px; padding: 4px 8px; border: 0; border-radius: 999px; font: inherit; color: var(--text);
    /* Fills left to right in its colour, in step with the cover, and stays filled when done. */
    background: linear-gradient(to right, color-mix(in srgb, var(--c) 30%, transparent) var(--level), color-mix(in srgb, var(--media-black) 25%, transparent) var(--level));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--c) 45%, transparent);
  }
  .kind { color: var(--c); }
  /* Not there yet: an empty grey slot, dashed, waiting to fill. */
  .todo { color: var(--muted); background: transparent; box-shadow: none; outline: 1px dashed color-mix(in srgb, var(--muted) 55%, transparent); outline-offset: -1px; }
  .todo .kind { color: var(--muted); }
  /* Needs you (missing BIOS, save conflict): the step's own colour, with a "!" that pulses once. */
  .fix { color: var(--c); animation: nudge 0.6s ease-out 2; }
  @keyframes nudge { 50% { transform: scale(1.4); } }
  @media (prefers-reduced-motion: reduce) { .fix { animation: none; } }
</style>
