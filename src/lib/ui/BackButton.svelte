<script lang="ts">
  // The one Back button: a plain arrow, light grey, white on hover or press. Info windows, open
  // folders and Settings on a phone all use it; a place only adds its own size or layout class. A controller has B for it,
  // so its focus never stops here.
  import Icon from "./Icon.svelte";
  let { label, onclick, class: extra = "" }: { label: string; onclick: () => void; class?: string } = $props();
</script>

<button class="back-button {extra}" data-nav-skip {onclick} aria-label={label} title={label}>
  <Icon name="back" size="28px" weight={2.2} />
</button>
