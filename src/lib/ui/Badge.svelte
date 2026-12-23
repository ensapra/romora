<script lang="ts">
  // A word or two on what something is: a pill beside a title, in a list or over a picture.
  import type { Snippet } from "svelte";

  let { tone = "plain", title, children }: {
    /** `solid` stands out, also over a picture. */
    tone?: "plain" | "accent" | "solid";
    title?: string;
    children: Snippet;
  } = $props();
</script>

<span class="badge {tone}" {title}>{@render children()}</span>

<style>
  .badge { flex: none; width: max-content; display: inline-flex; align-items: center; gap: 4px; padding: 3px 9px; border-radius: 999px; background: color-mix(in srgb, var(--text) 9%, transparent); color: var(--muted); font-size: var(--font-xs); font-weight: 600; letter-spacing: 0; text-transform: none; white-space: nowrap; }
  .accent { color: var(--accent); }
  .solid { background: var(--accent); color: var(--accent-ink); }
</style>
