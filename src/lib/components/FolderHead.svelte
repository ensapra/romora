<script lang="ts">
  // The header of an open console folder (Library and Store): back, the console's picture, name and a line.
  import ConsoleArt from "./ConsoleArt.svelte";

  let {
    id,
    name,
    line,
    backLabel,
    onBack,
    class: extra = "",
  }: { id: string; name: string; line: string; backLabel: string; onBack: () => void; class?: string } = $props();
</script>

<header class="folder-head {extra}">
  <button class="btn ghost back" onclick={onBack} aria-label={backLabel}>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
  </button>
  <span class="head-art"><ConsoleArt {id} /></span>
  <div>
    <h2>{name}</h2>
    <p class="muted">{line}</p>
  </div>
</header>
