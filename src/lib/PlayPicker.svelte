<script lang="ts">
  import { kindLabel } from "./ports";
  import { saveWarning } from "./saves";
  import AppThumb from "./AppThumb.svelte";
  import { catalogItem } from "./catalog.svelte";
  // Asked before a game downloads: which recomp or emulator to set up with it.
  // The recommended one is preselected, so confirming right away is always fine.
  import { onMount } from "svelte";
  import { api, type Game, type PlayOption } from "./api";
  import { focusFirst, onAction } from "./gamepad.svelte";
  import HintBar from "./HintBar.svelte";
  import { lib } from "./state.svelte";

  let { game, onConfirm, onClose }: { game: Game; onConfirm: (option: string | null, name: string | null) => void; onClose: () => void } =
    $props();

  let options = $state<PlayOption[] | null>(null);
  let chosen = $state<string | null>(null);
  let error = $state("");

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
    const previous = document.activeElement as HTMLElement | null;
    Promise.all([api.playOptions(game.platform, game.name), api.gameChoice(game.id).catch(() => null)])
      .then(([o, saved]) => {
        options = o;
        chosen = (saved && o.some((x) => x.id === saved) ? saved : o[0]?.id) ?? null;
        queueMicrotask(() => focusFirst("[data-chosen]"));
      })
      .catch((e) => {
        error = String(e);
        options = [];
        queueMicrotask(() => focusFirst("[data-primary]"));
      });
    const off = onAction((a) => {
      if (a === "back") {
        onClose();
        return true;
      }
    });
    return () => {
      off();
      previous?.focus({ preventScroll: true });
    };
  });

  function score(o: PlayOption) {
    if (!o.score.votes) return "No votes yet";
    return `${Math.round((o.score.average / 5) * 100)}% liked · ${o.score.votes} ${o.score.votes === 1 ? "vote" : "votes"}`;
  }

  function pick(id: string) {
    // Selecting the option that is already selected confirms it (one press on a controller).
    if (chosen === id) onConfirm(id, options?.find((o) => o.id === id)?.name ?? null);
    else chosen = id;
  }
</script>

<div class="scrim" onclick={onClose} role="presentation"></div>
<div class="panel" data-nav-scope role="dialog" aria-label="How to play {game.name}">
  <p class="platform">{game.platform_name}</p>
  <h2>How do you want to play {game.name}?</h2>
  <p class="muted lead">{summary}</p>

  {#if options === null}
    <div class="loading"><span></span><span></span><span></span></div>
  {:else if options.length === 0}
    <p class="muted">{error || "Nothing in the catalog plays this console on this device yet. The game still downloads."}</p>
  {:else}
    <ul role="radiogroup">
      {#each options as o (o.id)}
        <li>
          <button
            role="radio"
            aria-checked={chosen === o.id}
            class:on={chosen === o.id}
            data-chosen={chosen === o.id ? "" : undefined}
            onclick={() => pick(o.id)}
          >
            <span class="dot" aria-hidden="true"></span>
            <AppThumb item={catalogItem(o.id)} name={o.name} />
            <span class="name">
              <strong>{o.name}</strong>
              <span class="muted">
                {kindLabel(o)}{#if o.recommended}{" · "}<em>{o.favourite || o.my_vote === "up" ? "Your pick" : "Recommended"}</em>{/if}{#if installed(o.id)}{" · Installed"}{/if}
              </span>
              {#if saveWarning(o)}<span class="save-warning">{saveWarning(o)}</span>{/if}
            </span>
            <span class="muted score">{score(o)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="actions">
    <button class="btn primary" data-primary disabled={options === null} onclick={() => onConfirm(chosen, options?.find((o) => o.id === chosen)?.name ?? null)}>
      {action}
    </button>
    <button class="btn ghost" onclick={onClose}>Cancel</button>
  </div>
</div>

<HintBar hints={[{ action: "confirm", label: "Choose" }, { action: "back", label: "Cancel" }]} />

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgba(6, 7, 10, 0.72);
    backdrop-filter: blur(6px);
    z-index: 20;
  }
  .panel {
    position: fixed;
    z-index: 21;
    inset: 0;
    margin: auto;
    width: min(560px, calc(100% - 32px));
    height: fit-content;
    max-height: calc(100% - 48px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 26px;
    background: var(--surface);
    border-radius: 20px;
    animation: rise 0.2s ease-out;
  }
  .platform {
    margin: 0;
    color: var(--muted);
    font-size: 0.85rem;
  }
  h2 {
    margin: -6px 0 0;
    font-size: 1.35rem;
    line-height: 1.2;
  }
  .lead {
    margin: 0;
    font-size: 0.9rem;
  }
  ul {
    list-style: none;
    margin: 4px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  li button {
    --thumb-w: 72px;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 12px;
    border: 1px solid transparent;
    background: var(--surface-2);
    color: inherit;
    text-align: left;
    font: inherit;
  }
  li button.on {
    border-color: var(--accent);
  }
  li button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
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
  .name {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    font-size: 0.85rem;
  }
  .name strong {
    font-size: 0.95rem;
  }
  em {
    font-style: normal;
    color: var(--accent);
    font-weight: 600;
  }
  .score {
    font-size: 0.8rem;
    text-align: right;
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 6px;
  }
  .actions .ghost {
    margin-left: auto;
  }
  .loading {
    display: flex;
    gap: 6px;
    padding: 20px 0;
  }
  .loading span {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
    animation: pulse 1s infinite;
  }
  .loading span:nth-child(2) {
    animation-delay: 0.15s;
  }
  .loading span:nth-child(3) {
    animation-delay: 0.3s;
  }
  @keyframes pulse {
    50% {
      opacity: 0.2;
    }
  }
  @keyframes rise {
    from {
      transform: translateY(12px);
      opacity: 0;
    }
  }
  @media (max-width: 520px) {
    .score {
      display: none;
    }
  }
</style>
