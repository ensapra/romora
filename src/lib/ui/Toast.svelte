<script lang="ts">
  import type { Snippet } from "svelte";

  // One pop-up card: a tinted badge, a body and an optional close button. Used by the
  // notification stack and the small play window, so both look the same.
  let {
    badge,
    children,
    footer,
    tone = "accent",
    role,
    live,
    onClose,
    closeLabel = "Close",
    fill = false,
  }: {
    badge: Snippet;
    children: Snippet;
    /** Drawn last, over the bottom edge (the notification timer line). */
    footer?: Snippet;
    tone?: "accent" | "danger";
    role?: "status" | "alert";
    live?: "polite" | "assertive";
    onClose?: () => void;
    closeLabel?: string;
    /** Fills its own small window instead of floating over the app. */
    fill?: boolean;
  } = $props();
</script>

<div class="toast" class:danger={tone === "danger"} class:fill {role} aria-live={live}>
  <span class="badge" aria-hidden="true">{@render badge()}</span>
  <div class="body">{@render children()}</div>
  {#if onClose}
    <button class="close" aria-label={closeLabel} onclick={onClose}><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6 6 18" /></svg></button>
  {/if}
  {@render footer?.()}
</div>

<style>
  .toast {
    --tone: var(--accent);
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 14px 12px 16px 14px;
    overflow: hidden;
    background: color-mix(in srgb, var(--surface) 82%, transparent);
    backdrop-filter: blur(18px) saturate(1.3);
    border: 1px solid color-mix(in srgb, var(--text) 9%, transparent);
    border-radius: var(--radius-dialog);
    box-shadow: 0 18px 48px color-mix(in srgb, var(--media-black) 38%, transparent), inset 0 1px 0 color-mix(in srgb, var(--text) 6%, transparent);
    font-size: var(--font-small);
    line-height: 1.4;
  }
  .toast.danger { --tone: var(--danger); }
  .toast.fill { height: 100vh; box-sizing: border-box; align-items: center; padding: 16px 18px; border: 0; border-radius: 0; box-shadow: none; background: var(--surface); overflow-y: auto; }
  .badge {
    flex: none;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: var(--radius-control);
    color: var(--tone);
    background: color-mix(in srgb, var(--tone) 16%, transparent);
  }
  .badge :global(svg) { width: 19px; height: 19px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .badge :global(.fillpath) { fill: currentColor; stroke: none; }
  .body { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; padding-top: 1px; }
  .body :global(strong) { font-weight: 600; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .body :global(.text) { color: color-mix(in srgb, var(--text) 72%, transparent); overflow-wrap: anywhere; }
  .body :global(strong + .text) { font-size: var(--font-caption); }
  .body :global(.actions) { display: flex; gap: 8px; margin-top: 10px; }
  .body :global(.actions .btn) { padding: 6px 14px; font-size: var(--font-caption); }
  .close {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    margin: -4px -2px 0 0;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .close:hover, .close:focus-visible { background: color-mix(in srgb, var(--text) 8%, transparent); color: var(--text); }
  .close svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; }
</style>
