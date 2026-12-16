<script lang="ts">
  // Asked before Play when the game's save is another emulator's and has to be converted for
  // the one starting: a new save, convert and replace, or convert and keep the old one.
  import type { SaveChoice, SaveConversionPlan } from "$lib/api/api";
  import ChoiceDialog from "$lib/ui/ChoiceDialog.svelte";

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
  let remember = $state(false);
</script>

<ChoiceDialog kicker="Your save" title="Use your {game} save with {plan.emulator}?" {choices} confirm="Play" cancel="Cancel" onAnswer={(c) => onAnswer(c, c ? remember : false)}>
  {#snippet lead()}
    <code>{plan.from_file}</code> is from another emulator. {plan.emulator} reads <code>{plan.to_file}</code>, so Romora can convert it.
  {/snippet}
  <label class="remember">
    <input type="checkbox" bind:checked={remember} />
    <span>Never ask again <span class="muted">(change it in Settings › Saves)</span></span>
  </label>
</ChoiceDialog>

<style>
  .remember {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--font-body-sm);
  }
  .remember input {
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }
</style>
