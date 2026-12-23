<script lang="ts">
  import type { Snippet } from "svelte";
  let { heading, children }: { heading?: string; children: Snippet } = $props();
</script>

<section data-nav-section class="setting-group">
  {#if heading}<h3 class="section-title">{heading}</h3>{/if}
  {@render children()}
</section>
