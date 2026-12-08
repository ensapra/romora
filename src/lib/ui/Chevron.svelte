<script lang="ts">
  // The one chevron used by every prev/next arrow button (Store rows, banner): an SVG, so it sits
  // exactly centred in its button, unlike a ‹ › text glyph.
  let { dir }: { dir: "left" | "right" } = $props();
</script>

<svg class="chevron" viewBox="0 0 24 24" aria-hidden="true">
  <path d={dir === "left" ? "M15 6l-6 6 6 6" : "M9 6l6 6-6 6"} />
</svg>

<style>
  .chevron {
    width: 1.25em;
    height: 1.25em;
    display: block;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
