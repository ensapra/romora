<script lang="ts">
  // Search everything from any tab: library games, recomps and emulators in one list.
  // Works with a mouse, a keyboard, a touch screen (soft keyboard) or a controller (on-screen keyboard).
  import { onMount, tick } from "svelte";
  import { api, type Game, type StoreItem } from "./api";
  import { art, coverSrc } from "./artwork.svelte";
  import { focusFirst, onAction, pad } from "./gamepad.svelte";
  import { search, type Result, type ResultKind } from "./search";
  import HintBar from "./HintBar.svelte";
  import OnScreenKeyboard from "./OnScreenKeyboard.svelte";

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
  const found = $derived(search(query, games, items, installed));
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
  /** The letter shown when there's no picture, skipping a leading "The". */
  const letter = (title: string) => title.replace(/^the\s+/i, "").slice(0, 1);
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
      previous?.focus({ preventScroll: true });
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

<div class="scrim" onclick={onClose} aria-hidden="true"></div>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="panel" class:with-keyboard={keyboard} data-nav-scope role="dialog" aria-label="Search" tabindex="-1" onkeydown={redirectTyping}>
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
                    {#if covers[r.id]}
                      <img class="badge cover" src={covers[r.id]} alt="" />
                    {:else}
                      <span class="badge {r.kind}" aria-hidden="true">{letter(r.title)}</span>
                    {/if}
                    <span class="text">
                      <strong>{r.title}</strong>
                      <span class="muted">{r.detail}</span>
                    </span>
                    {#if r.ready}
                      <span class="ready">{r.kind === "game" ? "Ready" : "Installed"}</span>
                    {/if}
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
  .scrim {
    position: fixed;
    inset: 0;
    background: rgba(6, 7, 10, 0.72);
    backdrop-filter: blur(6px);
    z-index: 20;
    animation: fade 0.15s ease-out;
  }
  .panel {
    position: fixed;
    z-index: 21;
    top: max(56px, 8vh);
    left: 0;
    right: 0;
    margin: 0 auto;
    width: min(640px, calc(100% - 32px));
    max-height: calc(100% - max(56px, 8vh) - 48px);
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border-radius: 18px;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.45);
    overflow: hidden;
    animation: rise 0.18s ease-out;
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
    font-size: 1.1rem;
    outline: none;
  }
  input::-webkit-search-cancel-button {
    display: none;
  }
  .clear {
    border: 0;
    background: transparent;
    padding: 8px;
    border-radius: 8px;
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
    font-size: 0.92rem;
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
    font-size: 0.8rem;
    font-weight: 600;
    letter-spacing: 0;
    text-transform: none;
    padding: 4px 8px;
    border-radius: 8px;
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
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    border: 0;
    background: transparent;
    padding: 8px 10px;
    border-radius: 12px;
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
  .badge {
    flex: none;
    width: 34px;
    height: 34px;
    display: grid;
    place-items: center;
    border-radius: 10px;
    background: var(--surface-2);
    font-weight: 700;
    text-transform: uppercase;
  }
  .badge.cover {
    width: 30px;
    height: 40px;
    margin-inline: 2px;
    border-radius: 6px;
    object-fit: cover;
  }
  .result:hover .badge,
  .result:focus-visible .badge {
    background: var(--line);
  }
  .badge.recomp {
    color: var(--accent);
  }
  .badge.emulator {
    color: #7aa7ff;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .text > * {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .text strong {
    font-weight: 600;
  }
  .text .muted {
    font-size: 0.82rem;
  }
  .ready {
    flex: none;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--accent);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(-8px);
    }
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
