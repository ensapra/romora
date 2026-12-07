<script lang="ts">
  // "Show more (n)" / "Show less" under a cut-short list, or "Show backups (n)" / "Hide backups"
  // for a hidden one: one button, one look everywhere (ways to play, versions, backups).
  let { open, hidden, what, onToggle }: { open: boolean; hidden: number; what?: string; onToggle: () => void } = $props();
</script>

<button class="btn ghost compact-btn more-toggle" aria-expanded={open} onclick={onToggle}
  >{open ? (what ? `Hide ${what}` : "Show less") : `Show ${what ?? "more"}${hidden ? ` (${hidden})` : ""}`}</button
>

<style>
  .more-toggle { align-self: flex-start; }
</style>
