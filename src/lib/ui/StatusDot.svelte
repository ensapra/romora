<script lang="ts">
  import type { RommState } from "$lib/state/rommStatus.svelte";

  // A small coloured dot: green works, red doesn't, grey pulses while checking, hollow when off.
  let { state }: { state: RommState } = $props();
</script>

<span class="dot {state}" aria-hidden="true"></span>

<style>
  .dot {
    display: inline-block;
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 999px;
    background: var(--faint);
  }
  .ok {
    background: var(--accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 22%, transparent);
  }
  .error {
    background: var(--danger);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--danger) 22%, transparent);
  }
  .off {
    background: transparent;
    box-shadow: inset 0 0 0 1.5px var(--faint);
  }
  .checking {
    animation: pulse 1.1s ease-in-out infinite;
  }
  @keyframes pulse {
    50% { opacity: 0.35; }
  }
  @media (prefers-reduced-motion: reduce) {
    .checking { animation: none; }
  }
</style>
