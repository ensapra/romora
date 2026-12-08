<script lang="ts">
  // Search everything from any tab: library games, recomps and emulators in one list.
  // Works with a mouse, a keyboard, a touch screen (soft keyboard) or a controller (on-screen keyboard).
  import { onMount, tick } from "svelte";
  import { api, type Game, type StoreItem } from "$lib/api/api";
  import { art, coverSrc } from "$lib/state/artwork.svelte";
  import { focusFirst, focusItem, onAction, pad } from "$lib/state/gamepad.svelte";
  import { search, type Result, type ResultKind } from "$lib/utils/search";
  import AppRow from "$lib/components/AppRow.svelte";
  import { catalogItem } from "$lib/state/catalog.svelte";
  import { inStore } from "$lib/utils/ports";
  import { prefs } from "$lib/state/prefs.svelte";
  import HintBar from "$lib/ui/HintBar.svelte";
  import OnScreenKeyboard from "$lib/ui/OnScreenKeyboard.svelte";

  let {
    games,
    items,
    installed,
    initial = "",
    onPick,
    onShowAll,
    onClose,
  }: {
    games: Game[];
    items: StoreItem[];
    installed: Set<string>;
    initial?: string;
    onPick: (r: Result) => void;
    /** Show every match of one kind in its tab, filtered by the query. */
    onShowAll: (kind: ResultKind, query: string) => void;
    onClose: () => void;
  } = $props();

  /** The on-screen keyboard: on when search was opened with a controller. */
  const keyboard = pad.active;
  // Typing starts from the filter already applied (selected, so typing replaces it);
  // with a controller it starts empty, since deleting letter by letter is slow.
  // svelte-ignore state_referenced_locally
  let query = $state(keyboard ? "" : initial);
  let input = $state<HTMLInputElement>();

  const LIMIT: Record<ResultKind, number> = { game: 6, recomp: 4, emulator: 4 };
  // Like the Store: only what this device can have.
  const found = $derived(search(query, games, items.filter((i) => inStore(i, installed.has(i.id), prefs.hideAi)), installed));
  const groups = $derived(
    (
      [
        { kind: "game", label: "Games", list: found.games },
        { kind: "recomp", label: "Ports", list: found.recomps },
        { kind: "emulator", label: "Emulators", list: found.emulators },
      ] as const
    ).filter((g) => g.list.length),
  );
  const first = $derived(groups[0]?.list[0]);

  // Box art next to the games shown, fetched once each (the same cached covers the library uses).
  let covers = $state<Record<string, string | null>>({});
  let asked = new Set<string>();
  let coversVersion = art.version;
  $effect(() => {
    // Artwork settings or the cache changed: look up the shown covers again.
    if (art.version !== coversVersion) {
      coversVersion = art.version;
      asked = new Set();
      covers = {};
    }
    for (const r of found.games.slice(0, LIMIT.game)) {
      if (asked.has(r.id)) continue;
      asked.add(r.id);
      const g = games.find((x) => x.id === r.id);
      if (g?.cover) covers[r.id] = coverSrc(g.cover);
      if (g && !g.cover && g.has_cover)
        api.gameCover(g.id, "small").then((c) => (covers[g.id] = coverSrc(c))).catch(() => {});
    }
  });
  const typed = $derived(query.trim());

  function type(ch: string) {
    query += ch;
  }
  function backspace() {
    query = query.slice(0, -1);
  }
  async function toResults() {
    await tick();
    focusFirst("[data-result]");
  }

  onMount(() => {
    const previous = document.activeElement as HTMLElement | null;
    queueMicrotask(() => (keyboard ? focusFirst("[data-osk]") : (input?.focus(), input?.select())));
    const off = onAction((a) => {
      if (a === "back" || a === "search") {
        onClose();
        return true;
      }
      if (a === "options") {
        backspace();
        return true;
      }
      if (a === "menu") {
        toResults();
        return true;
      }
      // Tabs stay put while searching.
      if (a === "prev" || a === "next") return true;
    });
    return () => {
      off();
      focusItem(previous, { preventScroll: true });
    };
  });

  /** Typing on a physical keyboard while a result has focus goes into the search field. */
  function redirectTyping(e: KeyboardEvent) {
    if (e.target === input || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key.length === 1 && e.key !== " ") input?.focus();
    else if (e.key === "Backspace") {
      e.preventDefault();
      backspace();
      input?.focus();
    }
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (first) onPick(first);
  }
</script>

<div class="modal-scrim" onclick={onClose} aria-hidden="true"></div>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="panel modal" class:with-keyboard={keyboard} data-nav-scope role="dialog" aria-label="Search" tabindex="-1" onkeydown={redirectTyping}>
  <form class="bar" onsubmit={submit} role="search">
    <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="M16 16l4.5 4.5" /></svg>
    <input
      bind:this={input}
      bind:value={query}
      type="search"
      placeholder="Games, ports, emulators"
      aria-label="Search games, ports and emulators"
      autocomplete="off"
      autocapitalize="off"
      spellcheck="false"
      enterkeyhint="search"
      inputmode={keyboard ? "none" : "search"}
    />
    {#if query}
      <button type="button" class="clear" aria-label="Clear" onclick={() => ((query = ""), keyboard || input?.focus())}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7l10 10M17 7L7 17" /></svg>
      </button>
    {/if}
  </form>

  <div class="body">
    {#if keyboard}
      <OnScreenKeyboard onKey={type} onBackspace={backspace} onDone={toResults} />
    {/if}

    <div class="results" aria-live="polite">
      {#if !typed}
        <p class="muted hint">Type a title, a console such as “ps1” or “mega drive”, or a short name such as “oot” or “soh”.</p>
      {:else if !groups.length}
        <p class="muted hint">Nothing matches “{typed}”.</p>
      {:else}
        {#each groups as g (g.kind)}
          <section>
            <h3 class="section-title">
              <span>{g.label} <span class="count">{g.list.length}</span></span>
              {#if g.list.length > LIMIT[g.kind]}
                <button type="button" class="all" onclick={() => onShowAll(g.kind, typed)}>Show all</button>
              {/if}
            </h3>
            <ul>
              {#each g.list.slice(0, LIMIT[g.kind]) as r (r.id)}
                <li>
                  <button type="button" class="result" data-result onclick={() => onPick(r)}>
                    <AppRow item={r.kind === "game" ? undefined : catalogItem(r.id)} cover={covers[r.id]} title={r.title}>
                      {#snippet detail()}{r.detail}{/snippet}
                      {#if r.ready}
                        <span class="ready">{r.kind === "game" ? "Ready" : "Installed"}</span>
                      {/if}
                    </AppRow>
                  </button>
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      {/if}
    </div>
  </div>
</div>

<HintBar
  hints={[
    { action: "confirm", label: "Select" },
    { action: "options", label: "Delete" },
    { action: "menu", label: "Results" },
    { action: "back", label: "Close" },
  ]}
/>

<style>
  .panel {
    top: max(56px, 8vh);
    bottom: auto;
    left: 0;
    right: 0;
    margin: 0 auto;
    width: min(640px, calc(100% - 32px));
    max-height: calc(100% - max(56px, 8vh) - 48px);
    height: auto;
    display: flex;
    flex-direction: column;
    border-radius: var(--radius-dialog);
    box-shadow: 0 24px 60px color-mix(in srgb, var(--media-black) 45%, transparent);
    overflow: hidden;
    outline: none;
  }
  .panel.with-keyboard {
    width: min(1040px, calc(100% - 32px));
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 10px 6px 18px;
    border-bottom: 1px solid var(--line);
  }
  .bar > svg,
  .clear svg {
    width: 20px;
    height: 20px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    color: var(--muted);
  }
  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    padding: 14px 0;
    font-size: var(--font-lg);
    outline: none;
  }
  input::-webkit-search-cancel-button {
    display: none;
  }
  .clear {
    border: 0;
    background: transparent;
    padding: 8px;
    border-radius: var(--radius-sm);
    display: grid;
  }
  .clear:hover {
    background: var(--surface-2);
  }
  .body {
    display: flex;
    gap: 14px;
    min-height: 0;
    padding: 10px;
  }
  .with-keyboard .body :global(.osk) {
    flex: 0 0 min(440px, 48%);
    align-self: flex-start;
  }
  .results {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    max-height: 62vh;
  }
  .hint {
    margin: 10px 10px 14px;
    font-size: var(--font-body-sm);
    line-height: 1.5;
  }
  section + section {
    margin-top: 6px;
  }
  h3 {
    justify-content: space-between;
    margin: 6px 10px 4px;
  }
  .count {
    margin-left: 4px;
  }
  .all {
    border: 0;
    background: transparent;
    color: var(--accent);
    font-size: var(--font-caption);
    font-weight: 600;
    letter-spacing: 0;
    text-transform: none;
    padding: 4px 8px;
    border-radius: var(--radius-sm);
  }
  .all:hover {
    background: var(--surface-2);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .result {
    --thumb-w: 40px;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    border: 0;
    background: transparent;
    padding: 8px 10px;
    border-radius: var(--radius-card);
    text-align: left;
    transition: background 0.12s;
  }
  .result:hover,
  .result:focus-visible {
    background: var(--surface-2);
  }
  .result:focus-visible {
    outline-offset: -2px;
  }
  .ready {
    flex: none;
    font-size: var(--font-xs);
    font-weight: 600;
    color: var(--accent);
  }
  @media (max-width: 760px) {
    .body {
      flex-direction: column;
    }
    .with-keyboard .body :global(.osk) {
      flex: none;
      align-self: stretch;
    }
    .results {
      max-height: none;
    }
    .panel {
      top: 16px;
      max-height: calc(100% - 32px);
    }
    .body {
      overflow-y: auto;
    }
  }
</style>
