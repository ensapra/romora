<script lang="ts">
  // The one Back button: a plain arrow, light grey, white on hover or press. Info windows, open
  // folders and Settings on a phone all use it; a place only adds its own size or layout class. A controller has B for it,
  // so its focus never stops here.
  let { label, onclick, class: extra = "" }: { label: string; onclick: () => void; class?: string } = $props();
</script>

<button class="back-button {extra}" data-nav-skip {onclick} aria-label={label} title={label}>
  <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m14 6-6 6 6 6M8 12h12" /></svg>
</button>
