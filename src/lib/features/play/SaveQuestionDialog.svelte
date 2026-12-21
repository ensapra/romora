<script lang="ts" module>
  import type { SaveKeep } from "$lib/api/api";
  /** `retry`: check RomM again (after signing in, when that was the problem). `offline`: play
   * with this device's save. Anything else settles the save. */
  export type SaveAnswer = SaveKeep | "retry" | "offline";
</script>

<script lang="ts">
  // The player decides what happens to a game's saves (Pau, 2026-12-16): before Play when RomM
  // can't be reached, both copies changed, or a save is gone from RomM; after the game closed
  // when its save couldn't go up or met a newer one. The copy not kept always goes to Backups.
  import { api, type SaveQuestion } from "$lib/api/api";
  import ChoiceDialog, { type Choice } from "$lib/ui/ChoiceDialog.svelte";
  import { savedWhen } from "$lib/utils/saves";

  let { game, question: q, onAnswer }: { game: string; question: SaveQuestion; onAnswer: (a: SaveAnswer | null) => void } = $props();

  const before = $derived(q.when === "before_play");
  const kind = $derived(q.unreachable ? "unreachable" : q.conflicts.length ? "conflict" : "gone");
  const file = $derived((q.conflicts[0] ?? q.gone_from_romm[0])?.file_name ?? "");
  let program = $state<string | null>(null);
  $effect(() => {
    const name = file;
    if (name) api.savePrograms(q.game_id, [name]).then((p) => (program = p[name] ?? null)).catch(() => {});
  });
  const which = $derived(program ? `${program} save` : "save");
  let password = $state("");
  let error = $state("");

  const view = $derived.by((): { kicker: string; title: string; choices: Choice<SaveAnswer>[]; confirm: string; cancel: string } => {
    if (kind === "unreachable")
      return before
        ? {
            kicker: "RomM can't be reached",
            title: `Play ${game} without syncing its save?`,
            choices: [
              { id: "retry", label: q.sign_in ? "Sign in and try again" : "Try again", hint: "Check RomM again before playing." },
              q.has_save
                ? { id: "offline", label: "Play with this device's save", hint: "It goes up to RomM after you play, or before your next Play." }
                : { id: "offline", label: "Play without a save", hint: "This device has no save for it. RomM's stays on RomM." },
            ],
            confirm: "Continue",
            cancel: "Stop",
          }
        : {
            kicker: "Save not uploaded",
            title: `${game}'s save didn't reach RomM`,
            choices: [{ id: "retry", label: q.sign_in ? "Sign in and try again" : "Try again", hint: "Upload it now." }],
            confirm: "Continue",
            cancel: "Later",
          };
    const conflict = q.conflicts[0];
    if (kind === "conflict")
      return {
        kicker: "Save changed in two places",
        title: `Which ${game} save do you keep?`,
        choices: [
          { id: "device", label: "Keep this device's", hint: `Saved ${savedWhen(conflict.device_modified)}. RomM's copy goes to Backups.` },
          { id: "romm", label: "Keep RomM's", hint: `Saved ${savedWhen(conflict.romm_modified)}. This device's copy goes to Backups.` },
        ],
        confirm: before ? "Keep and play" : "Keep",
        cancel: before ? "Stop" : "Decide later",
      };
    return {
      kicker: "Save gone from RomM",
      title: `Upload ${game}'s save to RomM again?`,
      choices: [
        { id: "device", label: "Upload it again", hint: "RomM gets this device's copy back." },
        { id: "here", label: "Keep it only here", hint: "It stays on this device and isn't uploaded again." },
      ],
      confirm: before ? "Continue" : "Done",
      cancel: before ? "Stop" : "Decide later",
    };
  });

  async function answer(a: SaveAnswer | null) {
    if (a === "retry" && q.sign_in) {
      error = "";
      try {
        if (!password) throw "Enter your RomM password to sign in again.";
        await api.rommSignInAgain(password);
      } catch (e) {
        error = String(e);
        return;
      }
    }
    onAnswer(a);
  }
</script>

<ChoiceDialog kicker={view.kicker} title={view.title} choices={view.choices} confirm={view.confirm} cancel={view.cancel} onAnswer={answer}>
  {#snippet lead()}
    {#if kind === "unreachable"}
      {q.unreachable}{before ? "" : ". Your save is safe on this device and uploads before your next Play."}
    {:else if kind === "conflict"}
      The <strong title={file}>{which}</strong> changed on this device and on RomM since they last synced.{q.conflicts.length > 1 ? ` The choice applies to all ${q.conflicts.length} of its save files.` : ""}
    {:else}
      RomM had the <strong title={file}>{which}</strong> when it last synced, and doesn't any more.
    {/if}
  {/snippet}
  {#if kind === "unreachable" && q.sign_in}
    <input class="field" type="password" placeholder="RomM password" aria-label="RomM password" bind:value={password} autocomplete="current-password" />
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</ChoiceDialog>
