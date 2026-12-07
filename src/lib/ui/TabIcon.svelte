<script lang="ts">
  let { name }: { name: "play" | "library" | "saves" | "store" | "downloads" } = $props();
</script>

<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#if name === "play"}<path d="m3 10 9-7 9 7v10a1 1 0 0 1-1 1h-5v-7H9v7H4a1 1 0 0 1-1-1z" />
  {:else if name === "library"}<path d="M3 4v16M7 4v16M11 6v14M16 4l5 15M2 20h20" />
  {:else if name === "saves"}<path d="M4 3h14l3 3v15H3V3h1zm3 0v7h10V3M7 21v-8h10v8" />
  {:else if name === "store"}<path d="M4 9h16l-1 12H5L4 9zm3 0V6a5 5 0 0 1 10 0v3" />
  {:else}<path d="M12 3v12m0 0-4-4m4 4 4-4M4 19h16" />{/if}
</svg>

<style>svg { width: 18px; height: 18px; flex: none; }</style>
