<script lang="ts">
  // What a game, port or emulator is about: a few lines, and the rest on request.
  let { text }: { text: string } = $props();
  let expanded = $state(false);
</script>

<p class="pane-summary" class:clamped={!expanded}>{text}</p>
{#if text.length > 260}<button class="pane-more" onclick={() => (expanded = !expanded)}>{expanded ? "Less" : "More"}</button>{/if}
