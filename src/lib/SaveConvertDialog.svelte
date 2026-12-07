<script lang="ts">
  // Asked before Play when the game's save is another emulator's and has to be converted for
  // the one starting: a new save, convert and replace, or convert and keep the old one.
  import { onMount } from "svelte";
  import type { SaveChoice, SaveConversionPlan } from "./api";
  import { focusFirst, onAction } from "./gamepad.svelte";
  import HintBar from "./HintBar.svelte";

  let {
    game,
    plan,
    onAnswer,
  }: {
    game: string;
    plan: SaveConversionPlan;
    /** null: cancelled, the game doesn't start. */
    onAnswer: (choice: Exclude<SaveChoice, "ask"> | null, remember: boolean) => void;
  } = $props();

  const choices: { id: Exclude<SaveChoice, "ask">; label: string; hint: string }[] = [
    { id: "replace", label: "Convert and replace", hint: "Your save carries over. The old file moves to Backups." },
    { id: "keep", label: "Convert, keep the old one", hint: "Your save carries over. The old file stays as its own save." },
    { id: "new_save", label: "Start a new save", hint: "Nothing is converted. Your old save stays as it is." },
  ];
  let chosen = $state<Exclude<SaveChoice, "ask">>("replace");
  let remember = $state(false);

  onMount(() => {
    const previous = document.activeElement as HTMLElement | null;
    queueMicrotask(() => focusFirst("[data-chosen]"));
    const off = onAction((a) => {
      if (a === "back") {
        onAnswer(null, false);
        return true;
      }
    });
    return () => {
      off();
      previous?.focus({ preventScroll: true });
    };
  });

  function pick(id: Exclude<SaveChoice, "ask">) {
    // Picking the one already picked confirms it (one press on a controller).
    if (chosen === id) onAnswer(id, remember);
    else chosen = id;
  }
</script>

<div class="modal-scrim" onclick={() => onAnswer(null, false)} role="presentation"></div>
<div class="panel modal" data-nav-scope role="dialog" aria-label="Convert your save for {plan.emulator}">
  <p class="kicker">Your save</p>
  <h2>Use your {game} save with {plan.emulator}?</h2>
  <p class="muted lead">
    <code>{plan.from_file}</code> is from another emulator. {plan.emulator} reads <code>{plan.to_file}</code>, so Romora can convert it.
  </p>

  <ul class="choices" role="radiogroup" aria-label="What to do with your save">
    {#each choices as c (c.id)}
      <li class:selected={chosen === c.id}>
        <button
          class="pick"
          role="radio"
          aria-checked={chosen === c.id}
          data-chosen={chosen === c.id ? "" : undefined}
          onclick={() => pick(c.id)}
        >
          <span class="what">
            <strong>{c.label}</strong>
            <span class="muted">{c.hint}</span>
          </span>
        </button>
      </li>
    {/each}
  </ul>

  <label class="remember">
    <input type="checkbox" bind:checked={remember} />
    <span>Never ask again <span class="muted">(change it in Settings › Saves)</span></span>
  </label>

  <div class="actions">
    <button class="btn primary" data-primary onclick={() => onAnswer(chosen, remember)}>Play</button>
    <button class="btn ghost" onclick={() => onAnswer(null, false)}>Cancel</button>
  </div>
</div>

<HintBar hints={[{ action: "confirm", label: "Choose" }, { action: "back", label: "Cancel" }]} />

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 26px;
  }
  .kicker {
    margin: 0;
    color: var(--accent);
    font-size: 0.8rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  h2 {
    margin: -4px 0 0;
    font-size: 1.3rem;
    line-height: 1.25;
  }
  .lead {
    margin: 0;
    font-size: 0.9rem;
  }
  code {
    font-family: ui-monospace, "Cascadia Code", Consolas, monospace;
    font-size: 0.8rem;
    padding: 1px 5px;
    border-radius: 6px;
    background: var(--bg);
  }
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
    font-size: 0.85rem;
  }
  .remember {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.9rem;
  }
  .remember input {
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }
  .actions .ghost {
    margin-left: auto;
  }
</style>
