<script lang="ts">
  import { api, type Game, type PlayOption } from "./api";
  import { saveWarning } from "./saves";
  import { ratingLine } from "./playOptions";
  import AppThumb from "./AppThumb.svelte";
  import { catalogItem } from "./catalog.svelte";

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
  // Play uses the player's pick when it is still offered, else the top option.
  const inUse = $derived(options?.find((o) => o.id === choice)?.id ?? options?.[0]?.id ?? null);
  let error = $state("");
  let favourites = $state<Record<string, boolean>>({});

  $effect(() => {
    api
      .playOptions(game.platform, game.name)
      .then((o) => {
        options = o;
        favourites = Object.fromEntries(o.map((x) => [x.id, x.favourite]));
      })
      .catch((e) => (error = String(e)));
  });

  /** Favourites are the only thing kept: always ranked first for you. */
  async function toggleFavourite(o: PlayOption) {
    const next = !favourites[o.id];
    favourites[o.id] = next;
    try {
      await api.setFavourite(o.id, next);
      window.dispatchEvent(new Event("romora-prefs")); // settings sync picks it up
    } catch (e) {
      favourites[o.id] = !next;
      error = String(e);
    }
  }
</script>

{#if options && options.length}
  <section class="ways" aria-label="Ways to play">
    <h3 class="section-title">Ways to play</h3>
    <ul>
      {#each options as o (o.id)}
        <li class:selected={onChoose && inUse === o.id} aria-current={onChoose && inUse === o.id ? "true" : undefined}>
          <AppThumb item={catalogItem(o.id)} name={o.name} />
          <svelte:element
            this={onChoose ? "button" : "div"}
            class="name"
            role={onChoose ? undefined : "presentation"}
            aria-label={onChoose ? `Play with ${o.name}` : undefined}
            aria-pressed={onChoose ? inUse === o.id : undefined}
            onclick={onChoose ? () => inUse !== o.id && onChoose(o.id) : undefined}
          >
            <strong>{o.name}</strong>
            <span class="muted line">
              {o.kind === "port" ? "Port" : "Emulator"}{#if o.recommended}{" · "}<em>{o.favourite ? "Your pick" : "Recommended"}</em>{/if}{#if ratingLine(o)}{" · "}{ratingLine(o)}{/if}
            </span>
            {#if saveWarning(o)}<span class="save-warning" title={saveWarning(o)}>{saveWarning(o)}</span>{/if}
          </svelte:element>
          <button
            class="star"
            aria-label="Favourite"
            aria-pressed={!!favourites[o.id]}
            class:on={favourites[o.id]}
            title="Favourite: always ranked first for you"
            onclick={() => toggleFavourite(o)}>{favourites[o.id] ? "★" : "☆"}</button
          >
        </li>
      {/each}
    </ul>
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
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  li {
    --thumb-w: 64px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 10px;
    border-radius: 12px;
    background: var(--surface-2);
    /* The way Play uses is outlined; the others are one click away. */
    outline: 2px solid transparent;
    outline-offset: -2px;
    transition: outline-color 0.15s;
  }
  li.selected {
    outline-color: var(--accent);
  }
  .name {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    font-size: 0.85rem;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    text-align: left;
  }
  button.name:focus-visible {
    outline: none;
  }
  li:has(button.name:focus-visible) {
    outline-color: var(--accent);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 25%, transparent);
  }
  .name strong {
    font-size: 0.95rem;
  }
  em {
    font-style: normal;
    color: var(--accent);
    font-weight: 600;
  }
  .line {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .star {
    flex: none;
    width: 34px;
    height: 34px;
    border: 0;
    border-radius: 8px;
    background: none;
    color: var(--muted);
    font-size: 1.15rem;
  }
  .star:hover {
    background: var(--surface);
  }
  .star.on {
    color: #f5c542;
  }
  .star:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  @container (max-width: 420px) {
    li {
      --thumb-w: 56px;
      gap: 10px;
      padding: 8px 10px;
    }
  }
  .small {
    font-size: 0.85rem;
    margin: 0;
  }
</style>
