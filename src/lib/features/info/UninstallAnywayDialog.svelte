<script lang="ts">
  // Uninstalling an app deletes everything in it. Romora brings its games' last saves back first;
  // when it can't, the player decides, never Romora.
  import ChoiceDialog from "$lib/ui/ChoiceDialog.svelte";

  let { name, why, onAnswer }: { name: string; why: string; onAnswer: (yes: boolean) => void } = $props();
</script>

<ChoiceDialog
  kicker={name}
  title="Uninstall {name} and lose saves?"
  choices={[{ id: "anyway", label: "Uninstall anyway", hint: "The saves Romora couldn't bring back are deleted. Saves already in Romora stay" }]}
  confirm="Uninstall anyway"
  cancel="Keep it"
  onAnswer={(choice) => onAnswer(choice === "anyway")}
>
  {#snippet lead()}<p>{why}</p>{/snippet}
</ChoiceDialog>
