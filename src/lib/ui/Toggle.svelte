<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Props = Omit<HTMLButtonAttributes, "children" | "role" | "aria-checked"> & {
    checked: boolean;
    children?: Snippet;
  };
  let { checked, children, class: className = "", ...attributes }: Props = $props();
</script>

<button type="button" {...attributes} class="toggle {className}" role="switch" aria-checked={checked}>
  {#if children}<span class="toggle-label">{@render children()}</span>{/if}
  <span class="knob" class:on={checked} aria-hidden="true"></span>
</button>
