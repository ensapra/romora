<script lang="ts">
  import type { Snippet } from "svelte";
  import type { GameStatus } from "$lib/api/api";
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
    {#if busy}
      <span class="spin"></span>
    {:else if failed}
      <svg viewBox="0 0 24 24"><path d="M12 7.5v6M12 16.8v.2" /><circle cx="12" cy="12" r="9" /></svg>
    {:else if stage === "finished"}
      <svg viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5" /></svg>
    {:else}
      <svg viewBox="0 0 24 24"><path class="fillpath" d="M8 5.5v13l10.5-6.5z" /></svg>
    {/if}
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

<style>
  .spin { width: 16px; height: 16px; border-radius: 50%; border: 2px solid color-mix(in srgb, var(--tone) 30%, transparent); border-top-color: var(--tone); animation: spin 0.8s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spin { animation: none; } }
</style>
