<script lang="ts">
  import type { Snippet } from "svelte";
  import type { GameStatus } from "$lib/api/api";
  import Icon from "$lib/ui/Icon.svelte";
  import Toast from "$lib/ui/Toast.svelte";

  // Where a game is on its way to being played and back: the pop-up in the main window and
  // the small play window both show it with this.
  let {
    status,
    name,
    onClose,
    footer,
    children,
    fill = false,
  }: {
    /** Null while a shortcut's game is still being looked up. */
    status: GameStatus | null;
    name: string;
    onClose?: () => void;
    footer?: Snippet;
    /** Extra buttons under the text. */
    children?: Snippet;
    /** Fills the small play window. */
    fill?: boolean;
  } = $props();

  const stage = $derived(status?.stage ?? "preparing");
  const busy = $derived(stage === "preparing" || stage === "syncing");
  const failed = $derived(stage === "failed");
  const via = $derived(status?.with ? ` with ${status.with}` : "");
</script>

<Toast tone={failed ? "danger" : "accent"} role="status" live="polite" {onClose} {footer} {fill}>
  {#snippet badge()}
    <Icon name={busy ? "refresh" : failed ? "alert" : stage === "finished" ? "check" : "play"} size="19px" spin={busy} />
  {/snippet}
  <strong>{name}</strong>
  <span class="text">
    {#if !status}Opening…
    {:else if stage === "preparing"}{status.message ?? `Getting ready${via}…`}
    {:else if stage === "syncing"}Syncing saves…
    {:else if stage === "finished"}{status.message ?? "Saves are up to date."}
    {:else if failed}{status.message ?? "Something went wrong."}
    {:else}Playing{via}. Saves sync when it closes.{/if}
  </span>
  {@render children?.()}
</Toast>
