<script lang="ts">
  import Loading from "$lib/ui/Loading.svelte";
  import PlayOptionRow from "$lib/components/PlayOptionRow.svelte";
  // Asked before a game downloads: which recomp or emulator to set up with it.
  // The recommended one is preselected, so confirming right away is always fine.
  import { onMount } from "svelte";
  import { api, type Game, type PlayOption, type SaveCompatReport } from "$lib/api/api";
  import { focusSoon } from "$lib/input/focus";
  import Dialog from "$lib/ui/Dialog.svelte";
  import { lib } from "$lib/state/state.svelte";
  import { withFiles } from "$lib/state/catalog.svelte";
  import { firstOptions, recommendForSave } from "$lib/utils/playOptions";
  import MoreToggle from "$lib/ui/MoreToggle.svelte";

  let { game, onConfirm, onClose }: { game: Game; onConfirm: (option: string | null, name: string | null) => void; onClose: () => void } =
    $props();

  let options = $state<PlayOption[] | null>(null);
  let compat = $state<SaveCompatReport | null>(null);
  let chosen = $state<string | null>(null);
  let error = $state("");
  /** The top few, the rest under "Show more" (like Ways to play); the chosen one always shows. */
  let all = $state(false);
  const shown = $derived(firstOptions(options ?? [], all, chosen));

  const installed = (id: string) => lib.apps.some((a) => a.id === id);
  const chosenName = $derived(options?.find((o) => o.id === chosen)?.name ?? null);
  /** Says exactly what pressing the button fetches: the game, and the program only when it is missing. */
  const needsApp = $derived(!!chosen && !installed(chosen));
  const action = $derived(needsApp && chosenName ? `Download game + ${chosenName}` : "Download game");
  const summary = $derived(
    !chosenName
      ? "Romora downloads the game. You can choose how to play it later in the game's info."
      : needsApp
        ? `Romora downloads the game and installs ${chosenName}, then sets it up. You can change it later in the game's info.`
        : `${chosenName} is already installed, so only the game downloads. You can change it later in the game's info.`,
  );

  onMount(() => {
    Promise.all([api.playOptions(game.platform, game.name, game.id).then((o) => withFiles(o, installed)), api.gameChoice(game.id).catch(() => null)])
      .then(async ([found, saved]) => {
        compat = await api.saveCompat(game.id, found.map((x) => x.id)).catch(() => null);
        // The preselected one must work with the game's save.
        const o = recommendForSave(found, compat);
        options = o;
        chosen = (saved && o.some((x) => x.id === saved) ? saved : o[0]?.id) ?? null;
        queueMicrotask(() => focusSoon("[data-chosen]"));
      })
      .catch((e) => {
        error = String(e);
        options = [];
        queueMicrotask(() => focusSoon("[data-primary]"));
      });
  });

  function pick(id: string) {
    // Selecting the option that is already selected confirms it (one press on a controller).
    if (chosen === id) onConfirm(id, options?.find((o) => o.id === id)?.name ?? null);
    else chosen = id;
  }
</script>

<Dialog label="How to play {game.name}" kicker={game.platform_name} title="How do you want to play {game.name}?" closeLabel="Cancel" {onClose} first={["[data-chosen]", "[data-primary]"]}>
  <p class="muted lead">{summary}</p>

  {#if options === null}
    <Loading />
  {:else if options.length === 0}
    <p class="muted">{error || "No port or emulator plays this console on this device yet. The game still downloads."}</p>
  {:else}
    <ul role="radiogroup">
      {#each shown as o (o.id)}
        <li>
          <button
            role="radio"
            aria-checked={chosen === o.id}
            class:on={chosen === o.id}
            data-chosen={chosen === o.id ? "" : undefined}
            data-hint={chosen === o.id ? "Download" : "Choose"}
            onclick={() => pick(o.id)}
          >
            <PlayOptionRow option={o} installed={installed(o.id)} compat={compat?.options[o.id]} saveFile={compat?.file}>
              {#snippet lead()}<span class="dot" aria-hidden="true"></span>{/snippet}
            </PlayOptionRow>
          </button>
        </li>
      {/each}
    </ul>
    {#if all || shown.length < options.length}
      <MoreToggle open={all} hidden={options.length - shown.length} onToggle={() => (all = !all)} />
    {/if}
  {/if}

  {#snippet actions()}
    <button class="btn primary" data-primary disabled={options === null} onclick={() => onConfirm(chosen, options?.find((o) => o.id === chosen)?.name ?? null)}>
      {action}
    </button>
    <button class="btn ghost" onclick={onClose}>Cancel</button>
  {/snippet}
</Dialog>

<style>
  ul {
    list-style: none;
    margin: 4px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  li button {
    --thumb-w: 44px;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-radius: var(--radius-card);
    border: 1px solid transparent;
    background: var(--surface-2);
    color: inherit;
    text-align: left;
    font: inherit;
  }
  li button.on {
    border-color: var(--accent);
  }
  .dot {
    width: 16px;
    height: 16px;
    flex: none;
    border-radius: 50%;
    border: 2px solid var(--muted);
  }
  .on .dot {
    border-color: var(--accent);
    background: radial-gradient(var(--accent) 45%, transparent 50%);
  }
</style>
