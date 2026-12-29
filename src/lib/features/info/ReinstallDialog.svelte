<script lang="ts">
  // Android only updates an app with one signed by the same key. A copy of a port or emulator
  // from anywhere else has to go before Romora can install its own (docs/android-patching.md).
  import { api } from "$lib/api/api";
  import ChoiceDialog from "$lib/ui/ChoiceDialog.svelte";
  import { uninstallAsking } from "$lib/state/removal.svelte";
  import { loadApps } from "$lib/state/state.svelte";

  let { id, name, install, clash = false, onClose }: { id: string; name: string; /** Runs once the old copy is gone. */ install: () => Promise<void>; /** Told by the download itself, whose signature is another one. */ clash?: boolean; onClose: () => void } = $props();

  let busy = false;
  let problem = $state("");

  async function answer(choice: "reinstall" | null) {
    if (busy) return;
    if (!choice) return onClose();
    busy = true;
    problem = "";
    // Closing takes the props away.
    const next = install;
    try {
      if ((await uninstallAsking(name, (anyway) => api.uninstallForReinstall(id, anyway))).state === "gone") {
        onClose();
        await loadApps();
        await next();
      } else problem = `${name} is still installed, so nothing changed.`;
    } catch (e) {
      problem = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<ChoiceDialog
  kicker={name}
  title="Uninstall your copy of {name} first?"
  choices={[{ id: "reinstall", label: clash ? "Uninstall, then install the download" : "Uninstall, then install Romora's", hint: `Android asks you to confirm, then Romora installs ${name} again${clash ? "" : ", with save sync"}` }]}
  confirm="Uninstall"
  cancel="Keep my copy"
  onAnswer={answer}
>
  {#snippet lead()}
    {#if clash}
      <p>Your {name} and the one Romora downloaded are signed with different keys, so Android won't let one replace the other.</p>
    {:else}
      <p>This {name} wasn't installed by Romora, and Android won't let one replace the other.</p>
    {/if}
    <p><strong>Uninstalling deletes its data, including saves kept inside it.</strong> Back those up first, with the app's own export if it has one. You can also keep your copy: Play still works with it.</p>
  {/snippet}
  {#if problem}<p class="error small" role="alert">{problem}</p>{/if}
</ChoiceDialog>
