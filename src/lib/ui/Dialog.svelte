<script lang="ts">
  // Every dialog: a panel in the middle of a dimmed app, which takes focus and the controller while
  // it is open and gives focus back when it closes. Back, Esc and a click beside it all close it.
  import type { Snippet } from "svelte";
  import { controls, type Controls } from "$lib/input/controls.svelte";
  import { layer } from "$lib/input/layer";
  import { openLevel } from "$lib/input/layers";

  let {
    label,
    kicker,
    danger = false,
    title,
    onClose,
    closeLabel = "Close",
    first,
    more,
    class: className = "",
    children,
    actions,
  }: {
    /** What it is, for screen readers. */
    label: string;
    /** A small line over the title: what this is about. */
    kicker?: string;
    danger?: boolean;
    title?: string;
    onClose: () => void;
    /** What Back does here, in the hints. */
    closeLabel?: string;
    /** What gets focus, best first (input/layer.ts). */
    first?: string | string[];
    /** Its own buttons besides Back. */
    more?: Controls;
    class?: string;
    children: Snippet;
    /** The buttons at its foot, the main one first. */
    actions?: Snippet;
  } = $props();

  const level = openLevel();
</script>

<div class="modal-scrim" style:z-index={level} onclick={onClose} role="presentation"></div>
<div
  class="panel modal dialog-content {className}"
  style:z-index={level + 1}
  role="dialog"
  aria-modal="true"
  aria-label={label}
  tabindex="-1"
  use:layer={{ first, level }}
  use:controls={{ back: { label: closeLabel, run: onClose }, anywhere: true, ...more }}
>
  {#if kicker}<p class="kicker" class:danger-text={danger}>{kicker}</p>{/if}
  {#if title}<h2>{title}</h2>{/if}
  {@render children()}
  {#if actions}<div class="dialog-actions">{@render actions()}</div>{/if}
</div>
