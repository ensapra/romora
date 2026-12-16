<script lang="ts" module>
  export type Choice<T extends string> = { id: T; label: string; hint: string };
</script>

<script lang="ts" generics="Id extends string">
  // A question with a few answers, one picked at a time (the save dialogs before and after
  // Play). Controller first: the first answer has focus, picking the one already picked
  // confirms it (one press), Back answers null.
  import { onMount, type Snippet } from "svelte";
  import { openPanel } from "$lib/state/gamepad.svelte";
  import HintBar from "$lib/ui/HintBar.svelte";

  let {
    kicker,
    title,
    choices,
    initial = choices[0]?.id,
    confirm,
    cancel,
    onAnswer,
    lead,
    children,
  }: {
    kicker: string;
    title: string;
    choices: Choice<Id>[];
    initial?: Id;
    /** The main button's label. */
    confirm: string;
    /** The way out (Back, the scrim, its button): what it is called here. */
    cancel: string;
    /** null: the way out. */
    onAnswer: (choice: Id | null) => void;
    /** What the question is about, under the title. */
    lead?: Snippet;
    /** Anything below the answers (a checkbox). */
    children?: Snippet;
  } = $props();

  // svelte-ignore state_referenced_locally
  let chosen = $state<Id | undefined>(initial);

  onMount(() =>
    openPanel({
      first: "[data-chosen]",
      onAction: (a) => {
        if (a === "back") {
          onAnswer(null);
          return true;
        }
      },
    }),
  );

  function pick(id: Id) {
    if (chosen === id) onAnswer(id);
    else chosen = id;
  }
</script>

<div class="modal-scrim" onclick={() => onAnswer(null)} role="presentation"></div>
<div class="panel modal dialog-content" data-nav-scope role="dialog" aria-label={title}>
  <p class="kicker">{kicker}</p>
  <h2>{title}</h2>
  {#if lead}<div class="muted lead">{@render lead()}</div>{/if}

  <ul class="choices" role="radiogroup" aria-label={title}>
    {#each choices as c (c.id)}
      <li class:selected={chosen === c.id}>
        <button class="pick" role="radio" aria-checked={chosen === c.id} data-chosen={chosen === c.id ? "" : undefined} onclick={() => pick(c.id)}>
          <span class="what">
            <strong>{c.label}</strong>
            <span class="muted">{c.hint}</span>
          </span>
        </button>
      </li>
    {/each}
  </ul>

  {@render children?.()}

  <div class="dialog-actions">
    <button class="btn primary" data-primary disabled={!chosen} onclick={() => chosen && onAnswer(chosen)}>{confirm}</button>
    <button class="btn ghost" onclick={() => onAnswer(null)}>{cancel}</button>
  </div>
</div>

<HintBar hints={[{ action: "confirm", label: "Choose" }, { action: "back", label: cancel }]} />

<style>
  .choices > li {
    padding: 12px 14px;
  }
  .what {
    display: flex;
    flex-direction: column;
    gap: 2px;
    text-align: left;
  }
  .what .muted {
    font-size: var(--font-small);
  }
  .lead :global(code) {
    font-family: ui-monospace, "Cascadia Code", Consolas, monospace;
    font-size: var(--font-caption);
    padding: 1px 5px;
    border-radius: var(--radius-xs);
    background: var(--bg);
  }
</style>
