<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Game, type PlayOption, type Vote } from "./api";
  import { github, loadGithub } from "./github.svelte";
  import GithubAccount from "./GithubAccount.svelte";
  import { saveWarning } from "./saves";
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
  let votes = $state<Record<string, Vote>>({});
  let busy = $state("");
  let error = $state("");
  let askSignIn = $state(false);

  let favourites = $state<Record<string, boolean>>({});

  function load() {
    api
      .playOptions(game.platform, game.name)
      .then((o) => {
        options = o;
        votes = Object.fromEntries(o.map((x) => [x.id, x.my_vote]));
        favourites = Object.fromEntries(o.map((x) => [x.id, x.favourite]));
      })
      .catch((e) => (error = String(e)));
  }

  onMount(() => {
    load();
    if (!github.loaded) loadGithub();
  });

  // Signing in brings the player's votes and starred repos; reload to show them.
  let seenLogin: string | null | undefined;
  $effect(() => {
    const login = github.login;
    if (seenLogin !== undefined && login !== seenLogin) {
      askSignIn = false;
      load();
    }
    seenLogin = login;
  });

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

  const TIERS = { S: "Definitive", A: "Complete", B: "Playable", C: "Rough", D: "Experimental" } as const;

  function score(o: PlayOption) {
    const tier = o.tier ? `RecompHaven: ${TIERS[o.tier]}` : "";
    if (!o.score.votes) return tier || "No votes yet";
    const pct = Math.round((o.score.average / 5) * 100);
    return [`${pct}% liked · ${o.score.votes} ${o.score.votes === 1 ? "vote" : "votes"}`, tier].filter(Boolean).join(" · ");
  }

  let note = $state("");

  async function cast(o: PlayOption, v: "up" | "down") {
    const next: Vote = votes[o.id] === v ? "none" : v;
    const before = votes[o.id] ?? "none";
    busy = o.id;
    error = "";
    votes[o.id] = next;
    try {
      const shared = await api.vote(game.platform, game.name, o.id, next);
      note = shared
        ? "Your vote counts for everyone within the hour."
        : github.login
          ? "Saved. It goes to GitHub as soon as it can."
          : "Saved on this device. Sign in with GitHub to share your votes.";
    } catch (e) {
      votes[o.id] = before;
      error = String(e);
    } finally {
      busy = "";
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
            <span class="muted">
              {o.kind === "port" ? "Port" : "Emulator"}{#if o.recommended}{" · "}<em>{o.favourite || o.my_vote === "up" ? "Your pick" : "Recommended"}</em>{/if}
            </span>
            <span class="muted score">{score(o)}</span>
            {#if saveWarning(o)}<span class="save-warning" title={saveWarning(o)}>{saveWarning(o)}</span>{/if}
          </svelte:element>
          <div class="thumbs">
            <button
              class="thumb star"
              aria-label="Favourite"
              aria-pressed={!!favourites[o.id]}
              class:on={favourites[o.id]}
              title="Favourite: always ranked first for you"
              onclick={() => toggleFavourite(o)}>{favourites[o.id] ? "★" : "☆"}</button
            >
              <button
                class="thumb"
                aria-label="Plays well"
                aria-pressed={votes[o.id] === "up"}
                class:on={votes[o.id] === "up"}
                disabled={busy === o.id}
                onclick={() => cast(o, "up")}>👍</button
              >
              <button
                class="thumb"
                aria-label="Plays badly"
                aria-pressed={votes[o.id] === "down"}
                class:on={votes[o.id] === "down"}
                disabled={busy === o.id}
                onclick={() => cast(o, "down")}>👎</button
              >
          </div>
        </li>
      {/each}
    </ul>
    {#if askSignIn && !github.login}
      <GithubAccount />
    {/if}
    {#if error}<p class="error small">{error}</p>{/if}
    {#if note}
      <p class="muted small">{note}</p>
    {/if}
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
    --thumb-w: 72px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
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
  .thumbs {
    display: flex;
    gap: 6px;
  }
  .thumb {
    width: 40px;
    height: 40px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--surface);
    font-size: 1.05rem;
    filter: grayscale(1);
    opacity: 0.7;
  }
  .thumb.on {
    filter: none;
    opacity: 1;
    border-color: var(--accent);
  }
  .star {
    filter: none;
    color: var(--muted);
  }
  .star.on {
    color: #f5c542;
  }
  /* Narrow, as under the cover: name on its own line, the buttons below it. */
  @container (max-width: 420px) {
    li {
      flex-wrap: wrap;
      row-gap: 8px;
    }
    .name {
      flex-basis: 100%;
    }
    .thumbs {
      margin-left: auto;
    }
  }
  .thumb:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .small {
    font-size: 0.85rem;
    margin: 0;
  }
</style>
