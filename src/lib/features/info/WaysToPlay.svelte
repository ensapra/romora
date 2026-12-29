<script lang="ts">
  import MoreToggle from "$lib/ui/MoreToggle.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import { api, type Game, type PlayOption, type SaveCompatReport } from "$lib/api/api";
  import PlayOptionRow from "$lib/components/PlayOptionRow.svelte";
  import { openApp, withFiles } from "$lib/state/catalog.svelte";
  import { lib } from "$lib/state/state.svelte";
  import { recommendForSave, firstOptions } from "$lib/utils/playOptions";
  import FavouriteButton from "$lib/components/FavouriteButton.svelte";

  let {
    game,
    choice = null,
    onChoose,
  }: {
    game: Game;
    /** The way to play the player picked for this game; Play uses it. */
    choice?: string | null;
    onChoose?: (id: string) => void;
  } = $props();

  let options = $state<PlayOption[] | null>(null);
  /** Whether the game's current save works with each way to play. */
  let compat = $state<SaveCompatReport | null>(null);
  let error = $state("");
  let favourites = $state<Record<string, boolean>>({});
  /** The first few, like a port's versions; the one in use always shows. */
  let all = $state(false);
  const ordered = $derived(recommendForSave((options ?? []).map((o) => ({ ...o, favourite: favourites[o.id] ?? o.favourite })), compat));
  // Play uses the player's pick when it is still offered, else the top option.
  const inUse = $derived(ordered.find((o) => o.id === choice)?.id ?? ordered[0]?.id ?? null);
  const shown = $derived(firstOptions(ordered, all, inUse));

  $effect(() => {
    api
      .playOptions(game.platform, game.name, game.id)
      // Ways with no file for this device aren't offered: they would only fail to download.
      .then((o) => withFiles(o, (id) => lib.apps.some((a) => a.id === id)))
      .then((o) => {
        options = o;
        api.saveCompat(game.id, o.map((x) => x.id)).then((c) => (compat = c), () => {});
        favourites = Object.fromEntries(o.map((x) => [x.id, x.favourite]));
      })
      .catch((e) => (error = String(e)));
  });

</script>

{#if options && options.length}
  <section class="ways" aria-label="Ways to play">
    <h3 class="section-title">Ways to play</h3>
    <ul class="choices">
      {#each shown as o (o.id)}
        <li class:selected={onChoose && inUse === o.id} aria-current={onChoose && inUse === o.id ? "true" : undefined}>
          <svelte:element
            this={onChoose ? "button" : "div"}
            class="pick"
            role={onChoose ? undefined : "presentation"}
            aria-label={onChoose ? `Play with ${o.name}` : undefined}
            aria-pressed={onChoose ? inUse === o.id : undefined}
            onclick={onChoose ? () => inUse !== o.id && onChoose(o.id) : undefined}
          >
            <PlayOptionRow option={o} compat={compat?.options[o.id]} saveFile={compat?.file} />
          </svelte:element>
          <FavouriteButton id={o.id} bind:on={favourites[o.id]} onError={(e) => (error = e)} />
          <button class="star info" aria-label="About {o.name}" title="About {o.name}: versions, links and what it does" onclick={() => openApp(o.id)}>
            <Icon name="info" size="19px" />
          </button>
        </li>
      {/each}
    </ul>
    {#if all || shown.length < options.length}
      <MoreToggle open={all} hidden={options.length - shown.length} onToggle={() => (all = !all)} />
    {/if}
    {#if error}<p class="error small">{error}</p>{/if}
  </section>
{:else if error}
  <p class="error small">{error}</p>
{/if}

<style>
  .ways {
    display: flex;
    flex-direction: column;
    gap: 8px;
    container-type: inline-size;
  }
  h3 {
    margin: 0;
  }
  .info {
    display: grid;
    place-items: center;
  }
  .info:hover {
    color: var(--text);
  }
  @container (max-width: 420px) {
    li {
      --thumb-w: 40px;
      gap: 10px;
      padding: 8px 10px;
    }
  }
  /* Beside the saves on a handheld: a long name takes two lines instead of losing its end. */
  @container (max-width: 380px) {
    li { gap: 4px; }
    .choices li :global(.text strong) { white-space: normal; line-height: 1.2; }
  }
</style>
